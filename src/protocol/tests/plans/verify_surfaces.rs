use super::*;

const TOOL: &str = "verify_surfaces";

fn cap() -> Value {
    json!({"part":{"name":"cap","shape":{"type":"box","center":[0.55,0,0],"size":[0.1,0.1,0.2]}}})
}

fn request() -> Value {
    // Reverse the insertion order to catch accidental matching by mesh index.
    json!({"checks":[
        {"name":"cap","unit":"cm","points":[[60,0,0]],"tolerance":0.02},
        {"name":"bar","unit":"mm","points":[[0,50,0],[500,0,0]],"tolerance":0.1}
    ]})
}

#[test]
fn discovery_and_both_transports_check_two_parts_at_one_revision() {
    let mut args = request();
    args["ifRevision"] = json!(2);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(
                1,
                "discover_tools",
                json!({"query":"verify assembly surfaces","details":true,"limit":1}),
            ),
            call(2, "put", put()),
            call(3, "put", cap()),
            call(4, TOOL, args.clone()),
            call(5, "inspect", json!({"name":"bar"})),
        ],
    );
    let hit = &rpc[1]["result"]["structuredContent"];
    assert_eq!(hit["ranked"][0], TOOL);
    assert_eq!(hit["groups"]["delivery"][0]["readOnly"], true);
    let schema = &descriptor(TOOL).unwrap()["inputSchema"];
    assert_eq!(schema["required"], json!(["checks"]));
    assert_eq!(schema["properties"]["checks"]["maxItems"], 32);
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":"put","args":cap()}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    let out = &rpc[4]["result"]["structuredContent"];
    assert_eq!(out, &nd[2]["result"]);
    assert_eq!(out["revision"], 2);
    assert_eq!(rpc[5]["result"]["structuredContent"]["revision"], 2);
    assert_eq!(out["pass"], true, "{out}");
    assert_eq!(out["partCount"], 2);
    assert_eq!(out["pointCount"], 3);
    assert_eq!(out["parts"][0]["name"], "cap");
    assert_eq!(out["parts"][0]["toleranceMm"], 0.2);
    assert_eq!(out["parts"][1]["name"], "bar");
    assert_eq!(out["parts"][1]["toleranceMm"], 0.1);
}

fn compare_singles(s: &mut Session, args: &Value) -> Value {
    let report = operations::run(s, TOOL, args.clone()).unwrap();
    let checks = args["checks"].as_array().unwrap();
    assert_eq!(report["parts"].as_array().unwrap().len(), checks.len());
    for (index, mut req) in checks.iter().cloned().enumerate() {
        if let Some(glb) = args.get("glbBase64") {
            req["glbBase64"] = glb.clone();
        }
        let mut single = operations::run(s, "measure_surface_error", req).unwrap();
        single.as_object_mut().unwrap().remove("revision");
        assert_eq!(report["parts"][index], single);
    }
    report
}

#[test]
fn a_packed_miss_fails_the_whole_assembly_and_replays_from_glb() {
    let mut s = Session::default();
    let mut bar = put();
    bar["part"]["shape"]["size"] = json!([1, 0.123446, 0.2]);
    operations::run(&mut s, "put", bar).unwrap();
    operations::run(&mut s, "put", cap()).unwrap();
    let mut args = request();
    args["checks"][1]["points"] = json!([[0, 61.723, 0]]);
    args["checks"][1]["tolerance"] = json!(0.001);
    let live = compare_singles(&mut s, &args);
    assert_eq!(live["parts"][0]["pass"], true);
    assert_eq!(live["parts"][1]["native"]["pass"], true);
    assert_eq!(live["parts"][1]["packed"]["pass"], false);
    assert_eq!(live["pass"], false);
    for standard in [false, true] {
        let file = operations::run(
            &mut s,
            "export",
            json!({"format":"glb","standard":standard}),
        )
        .unwrap();
        args["glbBase64"] = file["dataBase64"].clone();
        let delivered = compare_singles(&mut Session::default(), &args);
        assert_eq!(delivered["pass"], standard);
        let source = if standard { "native" } else { "packed" };
        for i in 0..2 {
            assert_eq!(delivered["parts"][i]["delivered"], live["parts"][i][source]);
        }
    }
    assert_eq!(s.revision, 2);
}

#[test]
fn reject_incomplete_or_ambiguous_checks_and_stale_revisions() {
    let mut s = Session::default();
    operations::run(&mut s, "put", put()).unwrap();
    // The live scene contains both parts, the supplied file only one.
    let file = operations::run(&mut s, "export", json!({"format":"glb"})).unwrap();
    operations::run(&mut s, "put", cap()).unwrap();
    let mut stale = request();
    stale["ifRevision"] = json!(1);
    assert_eq!(
        operations::run(&mut s, TOOL, stale).unwrap_err().code,
        "revision_conflict"
    );
    let positional = json!({"checks":[["bar", [[0.5,0,0]],0.01]]});
    assert!(operations::run(&mut s, TOOL, positional).is_err());
    let mut partial = request();
    partial["glbBase64"] = file["dataBase64"].clone();
    let mut unnamed = request();
    unnamed["checks"][1].as_object_mut().unwrap().remove("name");
    for args in [json!({}), json!({"checks":[]}), partial, unnamed] {
        assert!(operations::run(&mut s, TOOL, args).is_err());
    }
    for (key, value) in [
        ("name", json!("cap")),
        ("name", json!("missing")),
        ("name", json!("")),
        ("unit", json!("yard")),
        ("points", json!([])),
        ("points", json!([[0, 0]])),
        ("tolerance", json!(-1)),
    ] {
        let mut args = request();
        args["checks"][1][key] = value;
        assert!(operations::run(&mut s, TOOL, args).is_err(), "{key}");
    }
    assert_eq!(s.revision, 2);
}

#[test]
fn group_and_point_limits_apply_to_the_whole_request() {
    let mut s = Session::default();
    let mut checks = Vec::new();
    for n in 0..33 {
        let mut part = put();
        part["part"]["name"] = json!(format!("bar{n}"));
        operations::run(&mut s, "put", part.clone()).unwrap();
        checks.push(json!({"name":part["part"]["name"],"points":[[0.5,0,0]],"tolerance":0.001}));
    }
    assert!(operations::run(&mut s, TOOL, json!({"checks":checks})).is_err());
    checks.pop();
    checks[0]["points"] = json!(vec![[0.5, 0., 0.]; 16_384 - 31]);
    let out = operations::run(&mut s, TOOL, json!({"checks":checks})).unwrap();
    assert_eq!(out["pointCount"], 16_384);
    assert_eq!(out["partCount"], 32);
    assert_eq!(out["pass"], true);
    checks[1]["points"] = json!([[0.5, 0, 0], [0.5, 0, 0]]);
    assert!(operations::run(&mut s, TOOL, json!({"checks":checks})).is_err());
    assert_eq!(s.revision, 33);
}
