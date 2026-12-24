#[path = "model_recipe/calibration.rs"]
mod calibration;
#[path = "model_recipe/generators.rs"]
mod generators;
#[path = "model_recipe/joint_fit.rs"]
mod joint_fit;
#[path = "model_recipe/transaction.rs"]
mod transaction;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};

const TOOL: &str = "model_recipe";

fn recipe() -> Value {
    json!({
        "parameters":{"count":3,"height":12,"pitch":10,
            "step":{"$div":["$pitch",1000]},
            "width":{"$add":[2,{"$mul":["$pitch",{"$sub":["$count",1]}]}]}},
        "scene":{"version":1,"unit":"mm","name":"Rack","parts":[
            {"name":"fin","shape":{"type":"box","size":[2,"$height",6]}}]},
        "steps":[
            {"op":"scene_linear_array","saveAs":"fins",
                "args":{"parts":["fin"],"count":"$count","step":["$step",0,0]}},
            {"op":"scene_material","use":"fins","args":{"color":"#116688","material":{}}}],
        "checks":[{"id":"size","tool":"check_scale","args":{
            "unit":"mm","expectedSize":["$width","$height",6],"tolerance":0.001}}]
    })
}

#[test]
fn discover_and_replay_variants_match_explicit_proposals() {
    let mut s = Session::default();
    let query = json!({"query":"parametric modelling recipe","limit":1,"details":true});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    assert_eq!(hits["groups"]["modelling"][0]["readOnly"], true);

    for (count, height) in [(3, 12), (5, 17)] {
        let mut spec = recipe();
        if count != 3 {
            spec["overrides"] = json!({"count":count,"height":height});
        }
        let proposal = run(&mut s, TOOL, spec).unwrap();
        let mut names = vec!["fin".to_owned()];
        names.extend((2..=count).map(|i| format!("fin_{i}")));
        assert_eq!(proposal["pass"], true, "{proposal}");
        assert_eq!(
            proposal["parameters"]["width"].as_f64(),
            Some((2 + 10 * (count - 1)) as f64)
        );
        assert_eq!(proposal["selections"]["fins"], json!(names));
        assert_eq!(proposal["steps"][0]["added"], json!(names[1..]));
        assert_eq!(proposal["steps"][1]["partCount"], count);
        assert_eq!(proposal["checks"][0]["pass"], true);

        let seed = json!({"version":1,"unit":"mm","name":"Rack","parts":[
            {"name":"fin","shape":{"type":"box","size":[2,height,6]}}]});
        let array = json!({"scene":seed,"parts":["fin"],"count":count,"step":[0.01,0,0]});
        let repeated = run(&mut s, "scene_linear_array", array).unwrap();
        let material =
            json!({"scene":repeated["scene"],"parts":names,"color":"#116688","material":{}});
        let manual = run(&mut s, "scene_material", material).unwrap();
        assert_eq!(proposal["scene"], manual["scene"]);
        assert_eq!(s.revision, 0);
    }
}

#[test]
fn live_input_guard_and_added_only_capture_leave_session_unchanged() {
    let mut s = Session::default();
    let seed = json!({"version":1,"name":"Part","parts":[
        {"name":"pin","color":"#112233","shape":{"type":"box","size":[1,1,1]}}]});
    run(&mut s, "load", json!({"scene":seed})).unwrap();
    let before = s.scene();
    let mut args = json!({"ifRevision":1,"steps":[
        {"op":"scene_clone","saveAs":"copies","capture":"added","args":{
            "parts":["pin"],"prefix":"new_","offset":[3,0,0]}},
        {"op":"scene_material","use":"copies","args":{"material":{},"color":"#AABBCC"}}]});
    let reply = run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(reply["revision"], 1);
    assert_eq!(reply["selections"]["copies"], json!(["new_pin"]));
    assert_eq!(reply["scene"]["parts"][0]["color"], "#112233");
    assert_eq!(reply["scene"]["parts"][1]["color"], "#AABBCC");

    args["ifRevision"] = json!(0);
    assert_eq!(
        run(&mut s, TOOL, args).unwrap_err().code,
        "revision_conflict"
    );
    let mut bad = recipe();
    bad["checks"][0]["args"]["expectedSize"][0] = json!(999);
    let failed = run(&mut s, TOOL, bad).unwrap();
    assert_eq!(failed["pass"], false);
    assert_eq!(failed["checks"][0]["pass"], false);
    assert!(failed.get("scene").is_none());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn every_scene_tool_example_matches_the_standalone_scene_and_baking() {
    let mut s = Session::default();
    let list = run(&mut s, "discover_tools", json!({"group":"modelling"})).unwrap();
    let mut count = 0;
    for name in list["groups"]["modelling"].as_array().unwrap() {
        let op = name.as_str().unwrap();
        if !op.starts_with("scene_") {
            continue;
        }
        let tool = run(&mut s, "discover_tools", json!({"name":op})).unwrap();
        let mut args = tool["tool"]["inputSchema"]["examples"][0].clone();
        let expected = run(&mut s, op, args.clone()).unwrap();
        let scene = args.as_object_mut().unwrap().remove("scene").unwrap();
        let request = json!({"scene":scene,"steps":[{"op":op,"args":args}]});
        let reply = run(&mut s, TOOL, request).unwrap_or_else(|e| panic!("{op}: {e:?}"));
        assert_eq!(reply["scene"], expected["scene"], "{op}");
        assert_eq!(
            reply["steps"][0]["bakedParts"], expected["bakedParts"],
            "{op}"
        );
        count += 1;
    }
    assert!(count >= 32);
    assert_eq!(s.revision, 0);
}

#[test]
fn late_failure_is_indexed_and_never_returns_a_partial_scene() {
    let mut s = Session::default();
    let mut spec = recipe();
    spec["steps"][1] =
        json!({"op":"scene_translate","args":{"parts":["missing"],"offset":[1,0,0]}});
    let fault = run(&mut s, TOOL, spec).unwrap_err();
    let report = fault.report.unwrap();
    assert_eq!(report["index"], 1);
    assert_eq!(report["op"], "scene_translate");
    assert!(report.get("scene").is_none());
    assert_eq!(s.revision, 0);
}

#[test]
fn reject_nested_execution_stale_selections_and_invalid_parameters() {
    let mut s = Session::default();
    let mut spec = recipe();
    for bad in [
        json!(["scene_bake", {}, null, null, null]),
        json!({"op":"scene_bake","args":{},"saveAs":null}),
        json!({"op":TOOL,"args":recipe()}),
        json!({"op":"transaction","args":{"steps":[]}}),
        json!({"op":"export","args":{"format":"glb"}}),
        json!({"op":"scene_translate","args":{"offset":[1,0,0],"typo":true}}),
        json!({"op":"scene_translate","args":{"offset":[1,0,0],"ifRevision":0}}),
        json!({"op":"scene_translate","args":{"offset":[1,0,0],"scene":recipe()["scene"]}}),
        json!({"op":"scene_bake","use":"fins","args":{"parts":["fin"]}}),
    ] {
        spec["steps"][1] = bad;
        assert!(run(&mut s, TOOL, spec.clone()).is_err(), "{spec}");
    }
    let mut stale = recipe();
    stale["steps"].as_array_mut().unwrap().insert(
        1,
        json!({
        "op":"scene_rename","args":{"names":{"fin":"fin_2","fin_2":"fin"}}}),
    );
    assert!(run(&mut s, TOOL, stale).is_err());
    for (key, value) in [
        ("overrides", json!({"step":2})),
        ("overrides", json!({"count":3.5})),
        ("parameters", json!({"x":"$y","y":"$x"})),
        ("steps", json!([])),
        (
            "steps",
            json!(vec![json!({"op":"scene_bake","args":{}}); 33]),
        ),
    ] {
        let mut args = recipe();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    assert_eq!(s.revision, 0);
}
