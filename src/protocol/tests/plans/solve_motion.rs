mod orientation;
use super::*;

const TOOL: &str = "solve_motion";

fn carriage() -> Value {
    json!({"part":{"name":"carriage","shape":{"type":"box","size":[0.03,0.03,0.03]}}})
}

fn example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][0].clone()
}

#[test]
fn discover_read_only_inverse_kinematics_and_its_input_contract() {
    let mut s = Session::default();
    for query in [
        "IK",
        "inverse kinematics",
        "move the end effector",
        "solve joint angles",
        "control tool orientation",
        "track quaternion targets",
        "solve poses",
    ] {
        let result = operations::run(
            &mut s,
            "discover_tools",
            json!({"query":query,"limit":1,"details":true}),
        )
        .unwrap();
        assert_eq!(result["ranked"][0], TOOL, "{query}");
        assert_eq!(result["groups"]["motion"][0]["readOnly"], true);
    }
    let tools = tools::descriptors(Mode::Full, true);
    let info = tools.iter().find(|t| t["name"] == TOOL).unwrap();
    assert_eq!(
        info["annotations"],
        json!({"readOnlyHint":true,"openWorldHint":false})
    );
    let input = &info["inputSchema"];
    assert_eq!(
        input["required"],
        json!(["plan", "part", "point", "controls", "targets"])
    );
    let fields = &input["properties"];
    assert_eq!(fields["targets"]["items"]["minItems"], 4);
    assert_eq!(fields["controls"]["uniqueItems"], true);
    assert_eq!(fields["tolerance"]["default"], 0.001);
    assert_eq!(fields["ease"]["default"], "linear");
    let plan = &fields["plan"]["properties"];
    assert!(plan.get("parameters").is_none());
    assert_eq!(
        plan["joints"]["items"]["properties"]["kind"]["enum"],
        json!(["hinge", "slider"])
    );
}

#[test]
fn gantry_tracks_the_example_path_and_replays_on_the_same_revision() {
    let mut args = example();
    args["ifRevision"] = json!(1);
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":carriage()}),
            json!({"op":TOOL,"args":args}),
            json!({"op":TOOL,"args":stale}),
            json!({"op":"inspect","args":{"name":"carriage"}}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let out = &nd[1]["result"];
    assert_eq!(out["revision"], 1);
    let report = &out["report"];
    assert_eq!(report["pass"], true, "{report}");
    assert_eq!(report["tolerance"], 0.001);
    assert!(report["maxError"].as_f64().unwrap() <= 0.001);
    let samples = report["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 9);
    for (i, sample) in samples.iter().enumerate() {
        let t = i as f64 / 8.;
        assert_eq!(sample["time"].as_f64().unwrap(), t);
        for (axis, joint, expected) in [(0, "feed", 0.16 * t), (1, "lift", 0.12 * t.min(1. - t))] {
            let target = sample["target"][axis].as_f64().unwrap();
            assert!((target - expected).abs() < 1e-9);
            let value = sample["values"][joint].as_f64().unwrap();
            assert!((value - target).abs() <= 0.001);
            assert!((sample["actual"][axis].as_f64().unwrap() - value).abs() < 1e-8);
        }
    }
    assert_eq!(nd[2]["error"]["code"], "revision_conflict");
    assert_eq!(nd[3]["result"]["revision"], 1);
    let replay = json!({"plan":out["motion"],"ifRevision":1});
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", carriage()),
            call(2, TOOL, args),
            call(3, TOOL, stale),
            call(4, "inspect", json!({"name":"carriage"})),
            call(5, "simulate_motion", replay),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    assert_eq!(
        rpc[3]["result"]["structuredContent"]["error"]["code"],
        "revision_conflict"
    );
    assert_eq!(rpc[4]["result"]["structuredContent"], nd[3]["result"]);
    assert_eq!(
        rpc[5]["result"]["structuredContent"]["report"]["pass"],
        true
    );
}

#[test]
fn a_target_miss_returns_evidence_without_a_replayable_motion() {
    let mut s = Session::default();
    operations::run(&mut s, "put", carriage()).unwrap();
    let before = s.inspect(None).unwrap();
    let mut args = example();
    args["targets"][1][2] = json!(0.3); // Lift limit is 0.1 m.
    let miss = operations::run(&mut s, TOOL, args).unwrap();
    assert_eq!(miss["report"]["pass"], false);
    assert!(miss["report"]["maxError"].as_f64().unwrap() > 0.001);
    assert_eq!(miss.get("motion"), Some(&Value::Null));
    for (field, value) in [
        ("part", json!("missing")),
        ("controls", json!(["feed", "feed"])),
        ("groups", json!({"drive":["carriage"]})),
        ("targets", json!([[0, 0, 0, 0], [0.5, 0.01, 0, 0]])),
        ("tolerance", json!(0)),
    ] {
        let mut bad = example();
        bad[field] = value;
        assert!(operations::run(&mut s, TOOL, bad).is_err(), "{field}");
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn group_selections_resolve_and_plan_checks_still_run_during_simulation() {
    let mut s = Session::default();
    operations::run(&mut s, "put", carriage()).unwrap();
    let mut args = example();
    args["groups"] = json!({"head":{"role":"tool","members":["carriage"]}});
    args["plan"]["joints"][1]["parts"] = json!(["@head"]);
    let checks = json!([{"kind":"travel","joint":"feed","min":0.25}]);
    args["plan"]["checks"] = checks.clone();
    let solved = operations::run(&mut s, TOOL, args).unwrap();
    assert_eq!(solved["report"]["pass"], true);
    assert_eq!(solved["motion"]["checks"], checks);
    let err = operations::run(
        &mut s,
        "simulate_motion",
        json!({"plan":solved["motion"],"ifRevision":1}),
    )
    .unwrap_err();
    assert_eq!(err.code, "motion_failed");
    assert_eq!(
        err.report.unwrap()["attempts"][0]["checks"][0]["pass"],
        false
    );
}
