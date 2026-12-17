use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn step<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("missing {id} in {report}"))
}

fn load_rail(s: &mut Session) {
    run(
        s,
        "load",
        json!({"scene":{"version":1,"name":"Stand","unit":"mm","parts":[
            {"name":"rail","shape":{"type":"box","size":[120,10,8]}}
        ]}}),
    )
    .unwrap();
}

#[test]
fn plan_before_modelling_then_rerun_with_measured_limits() {
    let mut s = Session::default();
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Check a printable rail","inputs":{"scale":{"unit":"cm"}}}),
    )
    .unwrap();
    assert!(!plan["missingInputs"].as_array().unwrap().is_empty());
    let workflow = &plan["workflow"];
    assert_eq!(step(workflow, "printing")["tool"], "manufacture");
    let empty = run(&mut s, "run_workflow", json!({"workflow":workflow})).unwrap();
    assert_eq!(empty["status"], "needs_input");
    assert_eq!(s.revision, 0);

    load_rail(&mut s);
    let before = s.scene();
    let mut args = json!({"workflow":workflow, "ifRevision":1,
        "inputs":{"scale":{"expectedSize":[120,10,8]}}});
    let failed = run(&mut s, "run_workflow", args.clone()).unwrap();
    assert_eq!(failed["status"], "failed");
    let scale = step(&failed, "scale");
    assert_eq!(scale["status"], "failed");
    assert_eq!(scale["result"]["unit"], "cm");
    assert_eq!(scale["result"]["pass"], false);
    assert_eq!(step(&failed, "review")["status"], "blocked");

    args["inputs"]["scale"]["expectedSize"] = json!([12, 1, 0.8]);
    args["inputs"]["review"] =
        json!({"requirements":[{"part":"rail","metric":"span_x_mm","max":100}]});
    let out = run(&mut s, "run_workflow", args.clone()).unwrap();
    assert_eq!(step(&out, "scale")["result"]["pass"], true);
    assert_eq!(step(&out, "review")["result"]["pass"], false);
    assert_eq!(out["status"], "failed");

    args["inputs"]["review"]["requirements"][0]["max"] = json!(121);
    let ok = run(&mut s, "run_workflow", args).unwrap();
    assert_eq!(ok["status"], "completed", "{ok}");
    for id in ["scale", "printing", "review"] {
        assert_eq!(step(&ok, id)["result"]["pass"], true, "{ok}");
    }
    assert!(ok.get("scene").is_none());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn missing_load_case_does_not_block_independent_print_checks() {
    let mut s = Session::default();
    load_rail(&mut s);
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Test stand","domains":["structural","printing"]}),
    )
    .unwrap();
    let out = run(&mut s, "run_workflow", json!({"workflow":plan["workflow"]})).unwrap();
    assert_eq!(out["status"], "needs_input", "{out}");
    assert_eq!(step(&out, "structural")["status"], "needs_input");
    assert_eq!(step(&out, "printing")["status"], "completed");
    assert_eq!(step(&out, "review")["status"], "blocked");
}

#[test]
fn generated_board_feeds_downstream_checks_and_requires_explicit_adoption() {
    let mut s = Session::default();
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Check a bare PCB","domains":["electronics"]}),
    )
    .unwrap();
    let mut args = json!({"workflow":plan["workflow"], "inputs":{
        "electronics":{"plan":{"version":1,"name":"Board","size_mm":[30,20],
            "thickness_mm":1.6,"components":[]}},
        "scale":{"part":"PCB","unit":"mm","expectedSize":[30,1.6,20]}
    }});
    let ok = run(&mut s, "run_workflow", args.clone()).unwrap();
    assert_eq!(ok["status"], "completed", "{ok}");
    assert_eq!(step(&ok, "scale")["result"]["pass"], true);
    assert_eq!(ok["scene"]["parts"][0]["name"], "PCB");
    assert_eq!(s.summary()["parts"], 0);

    args["inputs"]["scale"]["expectedSize"] = json!([40, 1.6, 20]);
    let failed = run(&mut s, "run_workflow", args.clone()).unwrap();
    assert_eq!(failed["status"], "failed");
    assert!(failed.get("scene").is_none());

    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("board");
    args["inputs"]["electronics"]["dir"] = json!(target);
    assert!(run(&mut s, "run_workflow", args).is_err());
    assert!(!target.exists());
    assert_eq!(s.revision, 0);
    assert_eq!(s.summary()["parts"], 0);
}

#[test]
fn reject_tampered_graphs_and_unsafe_or_stale_calls() {
    let mut s = Session::default();
    load_rail(&mut s);
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Print rail","domains":["printing"]}),
    )
    .unwrap();
    let workflow = &plan["workflow"];
    let before = s.scene();
    for (key, value) in [
        ("tool", json!("undo")),
        ("tool", json!("run_workflow")),
        ("dependsOn", json!(["review"])),
        ("args", json!({"path":"unwanted.json"})),
    ] {
        let mut changed = workflow.clone();
        changed["steps"][0][key] = value;
        assert!(
            run(&mut s, "run_workflow", json!({"workflow":changed})).is_err(),
            "{key}"
        );
    }
    let mut duplicate = workflow.clone();
    duplicate["steps"]
        .as_array_mut()
        .unwrap()
        .push(workflow["steps"][0].clone());
    assert!(run(&mut s, "run_workflow", json!({"workflow":duplicate})).is_err());
    for inputs in [
        json!({"typo":{}}),
        json!({"scale":{"ifRevision":1}}),
        json!({"printing":{"repair":true}}),
    ] {
        assert!(
            run(
                &mut s,
                "run_workflow",
                json!({"workflow":workflow,"inputs":inputs})
            )
            .is_err(),
            "{inputs}"
        );
    }
    let stale = run(
        &mut s,
        "run_workflow",
        json!({"workflow":workflow,"ifRevision":0}),
    )
    .unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn a_standalone_harness_includes_intentional_connector_contacts() {
    let mut s = Session::default();
    let lead: Value = serde_json::from_str(include_str!("../examples/wiring/lead.json")).unwrap();
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Design a wire harness","inputs":{"wiring":{"plan":lead}}}),
    )
    .unwrap();
    assert_eq!(plan["missingInputs"], json!([]));
    let out = run(&mut s, "run_workflow", json!({"workflow":plan["workflow"]})).unwrap();
    assert_eq!(out["status"], "completed", "{out}");
    assert_eq!(step(&out, "wiring")["result"]["pass"], true);
    assert!(out["scene"]["parts"].as_array().unwrap().len() > 2);
    assert_eq!(s.revision, 0);
}

#[test]
fn measured_requirements_gate_delivery_and_text_stays_for_review() {
    let mut s = Session::default();
    load_rail(&mut s);
    let plan = run(
        &mut s,
        "plan_design",
        json!({
            "brief":"Check a waterproof cover",
            "requirements":["Investigate corrosion"],
            "inputs":{"review":{"requirements":[{"metric":"span_x_mm","part":"rail","max":90}]}}
        }),
    )
    .unwrap();
    assert_eq!(plan["manualReview"][0], "Investigate corrosion");
    assert!(plan["manualReview"][1]
        .as_str()
        .unwrap()
        .contains("physical seals"));
    let out = run(&mut s, "run_workflow", json!({"workflow":plan["workflow"]})).unwrap();
    assert_eq!(out["manualReview"], plan["manualReview"]);
    assert_eq!(out["status"], "failed");
    assert_eq!(step(&out, "review")["result"]["pass"], false);
    assert!(out.get("nextTools").is_none());
}

#[test]
fn plan_connects_board_mates_harness_and_tolerance_checks() {
    let mut s = Session::default();
    let fixture = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    let src = fixture(include_str!("../examples/electronics/base.json"));
    run(&mut s, "load", json!({"scene":src})).unwrap();
    let initial = s.scene();
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Check PCB mates, wiring and tolerances"}),
    )
    .unwrap();
    let result=run(&mut s,"run_workflow",json!({
        "workflow":plan["workflow"],"ifRevision":1,
        "inputs":{
            "electronics":{"plan":fixture(include_str!("../examples/electronics/board.json"))},
            "mates":{"plan":fixture(include_str!("../examples/electronics/assembly.json"))},
            "wiring":{"plan":fixture(include_str!("../examples/electronics/wiring.json"))},
            "tolerances":{"plan":fixture(include_str!("../examples/electronics/tolerance.json"))},
            "scale":{"unit":"mm","part":"PCB","expectedSize":[64,1.6,38],"tolerance":0.01}
        }
    })).unwrap();
    assert_eq!(result["status"], "completed", "{}", result["steps"]);
    for id in [
        "electronics",
        "mates",
        "wiring",
        "scale",
        "tolerances",
        "review",
    ] {
        assert_eq!(step(&result, id)["result"]["pass"], true, "{id}");
    }
    assert_eq!(s.scene(), initial);
    assert_eq!(s.revision, 1);
    run(
        &mut s,
        "load",
        json!({"scene":result["scene"],"ifRevision":1}),
    )
    .unwrap();
    assert!(s.inspect(Some("PCB")).is_ok());
}
