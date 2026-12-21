use super::*;

const TOOL: &str = "motion_envelope";

fn fixture() -> Value {
    json!({"scene":{"name":"Transfer","version":1,"parts":[
        {"name":"carriage","shape":{"type":"box","size":[0.04,0.04,0.04]}},
        {"name":"stand","shape":{"type":"box","center":[1,0,0],"size":[0.05,0.1,0.05]}}
    ]}})
}

fn example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][0].clone()
}

#[test]
fn discover_an_offline_read_only_sweep_without_requiring_clearance_checks() {
    let mut s = Session::default();
    for query in ["swept volume", "keep-out zone", "space for moving parts"] {
        let hits = operations::run(
            &mut s,
            "discover_tools",
            json!({"query":query,"limit":1,"details":true}),
        )
        .unwrap();
        assert_eq!(hits["ranked"][0], TOOL, "{query}");
        assert_eq!(hits["groups"]["motion"][0]["readOnly"], true);
    }
    let tools = tools::descriptors(Mode::Full, true);
    let info = tools.iter().find(|t| t["name"] == TOOL).unwrap();
    assert_eq!(
        info["annotations"],
        json!({"readOnlyHint":true,"openWorldHint":false})
    );
    let input = &info["inputSchema"];
    assert_eq!(input["required"], json!(["plan", "cell"]));
    let fields = &input["properties"];
    assert_eq!(fields["cell"]["exclusiveMinimum"], 0);
    assert_eq!(fields["margin"]["default"], 0);
    assert_eq!(
        fields["plan"]["required"],
        json!(["name", "duration", "fps", "joints"])
    );
    let plan = &fields["plan"]["properties"];
    assert!(plan.get("parameters").is_none());
    assert_eq!(
        plan["joints"]["items"]["properties"]["kind"]["enum"],
        json!(["hinge", "slider"])
    );
}

#[test]
fn transports_return_the_same_reusable_scene_and_preserve_the_assembly() {
    let load = fixture();
    let mut args = example();
    args["ifRevision"] = json!(1);
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":load}),
            json!({"op":TOOL,"args":args}),
            json!({"op":TOOL,"args":stale}),
            json!({"op":"inspect","args":{"name":"carriage"}}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let out = &nd[1]["result"];
    assert_eq!(out["revision"], 1);
    let report = &out["report"];
    assert_eq!(report["parts"], json!(["carriage"]));
    assert_eq!(report["cell"], 0.01);
    assert_eq!(report["margin"], 0.005);
    assert!(report["min"][0].as_f64().unwrap() <= -0.025);
    assert!(report["max"][0].as_f64().unwrap() >= 0.425);
    assert!(report["max"][0].as_f64().unwrap() < 1.);
    assert!(!out["scene"]["parts"].as_array().unwrap().is_empty());
    assert!(report["boxes"].as_u64().unwrap() > 0);
    assert_eq!(nd[2]["error"]["code"], "revision_conflict");
    assert_eq!(nd[3]["result"]["revision"], 1);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", load),
            call(2, TOOL, args),
            call(3, TOOL, stale),
            call(4, "inspect", json!({"name":"carriage"})),
            call(5, "load", json!({"scene":out["scene"],"ifRevision":1})),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    assert_eq!(
        rpc[3]["result"]["structuredContent"]["error"]["code"],
        "revision_conflict"
    );
    assert_eq!(rpc[4]["result"]["structuredContent"], nd[3]["result"]);
    assert_eq!(rpc[5]["result"]["structuredContent"]["revision"], 2);
}

#[test]
fn optional_selection_defaults_to_all_driven_parts_and_rejects_stationary_parts() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let before = s.inspect(None).unwrap();
    let mut args = example();
    args["groups"] = json!({"loader":{"role":"payload","members":["carriage"]}});
    args["plan"]["joints"][0]["parts"] = json!(["@loader"]);
    args["parts"] = json!(["role:payload"]);
    let group = operations::run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(group, operations::run(&mut s, TOOL, example()).unwrap());
    let mut defaults = args.clone();
    let fields = defaults.as_object_mut().unwrap();
    fields.remove("parts");
    fields.remove("margin");
    let result = operations::run(&mut s, TOOL, defaults).unwrap();
    assert_eq!(result["report"]["parts"], json!(["carriage"]));
    assert_eq!(result["report"]["margin"].as_f64(), Some(0.));
    for (key, value) in [
        ("cell", json!(0)),
        ("cell", json!("10mm")),
        ("margin", json!(-0.1)),
        ("parts", json!([])),
        ("parts", json!(["stand"])),
        ("parts", json!(["missing"])),
        ("groups", json!({"loader":["payload",["carriage"]]})),
    ] {
        let mut bad = args.clone();
        bad[key] = value;
        assert!(operations::run(&mut s, TOOL, bad).is_err(), "{key}");
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn reserve_travel_in_a_second_assembly_before_routing_a_crossing_part() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let reserved = operations::run(&mut s, TOOL, example()).unwrap();
    let probe = json!({"part":{"name":"probe","shape":{
        "type":"box","center":[0.2,0,-0.2],"size":[0.02,0.02,0.02]
    }}});
    let path = json!({"request":{
        "parts":["probe"],"waypoints":[[0,0,0.4]],"clearance":0.002,
        "bounds":[[0,0,0],[0,0.2,0.4]],"fps":8,"duration":1
    }});

    // A path across the middle clears the parked carriage at x = 0.
    operations::run(&mut s, "put", probe.clone()).unwrap();
    let parked = operations::run(&mut s, "plan_motion_path", path.clone()).unwrap();
    assert_eq!(parked["route"]["direct"], true);

    // Replacing the assembly with its swept volume forces a detour.
    let mut layout = Session::default();
    operations::run(&mut layout, "load", json!({"scene":reserved["scene"]})).unwrap();
    operations::run(&mut layout, "put", probe).unwrap();
    let route = operations::run(&mut layout, "plan_motion_path", path).unwrap();
    assert_eq!(route["route"]["direct"], false);
    let check = operations::run(
        &mut layout,
        "simulate_motion",
        json!({"plan":route["motion"],"ifRevision":route["revision"]}),
    )
    .unwrap();
    assert_eq!(check["report"]["pass"], true);
}
