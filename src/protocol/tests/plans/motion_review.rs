use super::*;

const TOOL: &str = "review_motion";

fn fixture() -> Value {
    json!({"scene":{"name":"Transfer","version":1,"parts":[
        {"name":"carriage","shape":{"type":"box","size":[0.04,0.04,0.04]}},
        {"name":"stop","shape":{"type":"box","center":[0.2,0,0],"size":[0.02,0.09,0.09]}}
    ]}})
}

fn example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][0].clone()
}

#[test]
fn discovery_identifies_a_read_only_timeline_and_literal_plan() {
    let mut s = Session::default();
    for query in [
        "clearance over time",
        "collisions between frames",
        "closest approach",
    ] {
        let hits = operations::run(
            &mut s,
            "discover_tools",
            json!({"query":query,"limit":1,"details":true}),
        )
        .unwrap();
        assert_eq!(hits["ranked"][0], TOOL, "{query}");
        let hit = &hits["groups"]["motion"][0];
        assert_eq!(hit["readOnly"], true);
        assert_eq!(hit["required"], json!(["plan"]));
    }
    let tools = tools::descriptors(Mode::Full, true);
    let t = tools.iter().find(|t| t["name"] == TOOL).unwrap();
    assert_eq!(
        t["annotations"],
        json!({"readOnlyHint":true,"openWorldHint":false})
    );
    let props = &t["inputSchema"]["properties"];
    assert_eq!(props["substeps"]["maximum"], 16);
    assert_eq!(
        props["groups"],
        descriptor("animate").unwrap()["inputSchema"]["properties"]["groups"]
    );
    let fields = &props["plan"]["properties"];
    assert!(fields.get("parameters").is_none());
    assert_eq!(
        fields["joints"]["items"]["properties"]["kind"]["enum"],
        json!(["hinge", "slider"])
    );
    assert_eq!(
        fields["checks"]["contains"]["properties"]["kind"]["const"],
        "clearance"
    );
}

#[test]
fn both_transports_report_hidden_contact_without_changing_the_scene() {
    let load = fixture();
    let mut args = example();
    args["ifRevision"] = json!(1);
    let mut coarse = args.clone();
    coarse.as_object_mut().unwrap().remove("substeps");
    let mut stale = args.clone();
    stale["ifRevision"] = json!(0);
    let nd = exchange(
        false,
        &[
            json!({"op":"load","args":load}),
            json!({"op":TOOL,"args":coarse}),
            json!({"op":TOOL,"args":args}),
            json!({"op":TOOL,"args":stale}),
            json!({"op":"inspect","args":{"name":"carriage"}}),
        ],
    );
    let frames = &nd[1]["result"]["report"];
    assert_eq!(frames["substeps"], 1);
    assert_eq!(frames["sampleCount"], 2);
    assert_eq!(frames["clearancePass"], true);
    assert_eq!(nd[2]["ok"], true, "{}", nd[2]);
    let out = &nd[2]["result"];
    assert_eq!(out["revision"], 1);
    let report = &out["report"];
    assert_eq!(report["clearancePass"], false);
    assert_eq!(report["sampleCount"], 3);
    assert_eq!(report["times"][1], 0.5);
    let track = &report["tracks"][0];
    assert_eq!(track["closestIndex"], 1);
    assert_eq!(track["violations"], json!([{"first":1,"last":1,"worst":1}]));
    let samples = &track["samples"];
    assert!(samples[0].is_null() && samples[2].is_null());
    let hit = &samples[1];
    assert_eq!(hit["a"], "carriage");
    assert_eq!(hit["b"], "stop");
    assert_eq!(hit["distance"].as_f64(), Some(0.));
    assert_eq!(hit["pass"], false);
    assert_eq!(hit["points"].as_array().unwrap().len(), 2);
    assert_eq!(nd[3]["error"]["code"], "revision_conflict");
    assert_eq!(nd[4]["result"]["revision"], 1);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "load", load),
            call(2, TOOL, args),
            call(3, TOOL, stale),
            call(4, "inspect", json!({"name":"carriage"})),
        ],
    );
    assert_eq!(rpc[2]["result"]["isError"], false);
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    assert_eq!(
        rpc[3]["result"]["structuredContent"]["error"]["code"],
        "revision_conflict"
    );
    assert_eq!(rpc[4]["result"]["structuredContent"], nd[4]["result"]);
}

#[test]
fn group_selectors_resolve_on_the_current_revision_and_invalid_inputs_fail() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let before = s.inspect(None).unwrap();
    let mut args = example();
    args["groups"] = json!({"loader":{"role":"payload","members":["carriage"]}});
    args["plan"]["joints"][0]["parts"] = json!(["@loader"]);
    args["plan"]["checks"][0]["a"] = json!(["role:payload"]);
    assert_eq!(
        operations::run(&mut s, TOOL, args.clone()).unwrap(),
        operations::run(&mut s, TOOL, example()).unwrap()
    );
    for value in [json!(0), json!(17), json!(-1), json!(1.5), json!("2")] {
        let mut invalid = args.clone();
        invalid["substeps"] = value;
        assert!(operations::run(&mut s, TOOL, invalid).is_err());
    }
    let mut malformed = args.clone();
    malformed["groups"]["loader"] = json!(["payload", ["carriage"]]);
    args["plan"]["checks"] = json!([{"kind":"travel","joint":"slide","min":0.3}]);
    for invalid in [json!({}), json!({"plan":"motion.json"}), malformed, args] {
        assert!(
            operations::run(&mut s, TOOL, invalid.clone()).is_err(),
            "{invalid}"
        );
    }
    assert_eq!(s.inspect(None).unwrap(), before);
}

#[test]
fn a_planned_detour_can_be_reviewed_against_the_same_obstacle() {
    let mut s = Session::default();
    operations::run(&mut s, "load", fixture()).unwrap();
    let planner = "plan_motion_path";
    let args = descriptor(planner).unwrap()["inputSchema"]["examples"][0].clone();
    let route = operations::run(&mut s, planner, args).unwrap();
    assert_eq!(route["route"]["direct"], false);
    let result = operations::run(
        &mut s,
        TOOL,
        json!({"plan": route["motion"], "substeps": 2, "ifRevision": route["revision"]}),
    )
    .unwrap();
    let report = &result["report"];
    assert_eq!(report["clearancePass"], true);
    assert_eq!(report["tracks"][0]["violations"], json!([]));
    assert_eq!(
        report["sampleCount"],
        2 * route["route"]["samples"].as_u64().unwrap() - 1
    );
}
