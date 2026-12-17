use super::step;
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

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
fn a_standalone_harness_includes_intentional_connector_contacts() {
    let mut s = Session::default();
    let lead: Value =
        serde_json::from_str(include_str!("../../examples/wiring/lead.json")).unwrap();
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
fn plan_connects_board_mates_harness_and_tolerance_checks() {
    let mut s = Session::default();
    let fixture = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    let src = fixture(include_str!("../../examples/electronics/base.json"));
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
            "electronics":{"plan":fixture(include_str!("../../examples/electronics/board.json"))},
            "mates":{"plan":fixture(include_str!("../../examples/electronics/assembly.json"))},
            "wiring":{"plan":fixture(include_str!("../../examples/electronics/wiring.json"))},
            "tolerances":{"plan":fixture(include_str!("../../examples/electronics/tolerance.json"))},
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
