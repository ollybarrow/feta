use super::block;
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

#[test]
fn specialist_runs_the_requested_check_on_a_copy() {
    let mut s = Session::default();
    run(&mut s, "put", json!({"part":block()})).unwrap();
    run(
        &mut s,
        "edit",
        json!({"name":"rail","changes":{"color":"#ff0000"}}),
    )
    .unwrap();
    let source = s.scene();
    let input = json!({"parts":["rail"]});
    let check = run(&mut s, "inspect_geometry", input.clone()).unwrap();
    let report = run(
        &mut s,
        "spawn_specialist",
        json!({"role":"geometry","input":input,"ifRevision":2}),
    )
    .unwrap();
    assert_eq!(report["report"]["result"], check);
    assert_eq!(report["backend"], "builtin");
    assert_eq!(report["report"]["tool"], "inspect_geometry");
    for args in [
        json!({"role":"geometry","ifRevision":1}),
        json!({"role":"geometry","input":{"ifRevision":1}}),
        json!({"role":"geometry","task":"change the model"}),
        json!({"role":"geometry","input":{"dir":"test"}}),
        json!({"role":"geometry","command":"/bin/false"}),
        json!({"role":"edit"}),
        json!({"role":"spawn_specialist"}),
    ] {
        assert!(run(&mut s, "spawn_specialist", args).is_err());
    }
    assert_eq!(s.revision, 2);
    assert_eq!(s.scene(), source);
    run(&mut s, "undo", json!({})).unwrap();
    assert!(s.scene().parts[0].color.is_none());
}

#[cfg(unix)]
#[test]
fn operator_selected_worker_receives_data_and_cannot_apply_commands() {
    use super::server;
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let worker = dir.path().join("review worker");
    fs::write(
        &worker,
        r#"#!/bin/sh
test "$#" = 0 || exit 2
IFS= read -r data
case "$data" in
  *oversize*) head -c 70000 /dev/zero ;;
  *duplicate*) echo '{"summary":"one","summary":"two"}' ;;
  *) printf '{"summary":"My review","op":"remove","received":%s}\n' "$data" ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&worker, fs::Permissions::from_mode(0o700)).unwrap();
    let call = |task| json!({"op":"spawn_specialist","args":{"role":"review","backend":"worker","task":task}});
    let msgs = [
        json!({"op":"put","args":{"part":block()}}),
        call("Review my rail"),
        call("oversize"),
        call("duplicate"),
        json!({"op":"inspect"}),
    ];
    let replies = server(dir.path(), Some(&worker), &msgs);
    let reply = &replies[1]["result"]["report"];
    assert_eq!(reply["summary"], "My review");
    assert_eq!(reply["received"]["task"], "Review my rail");
    assert_eq!(reply["received"]["inspection"]["meshes"][0]["name"], "rail");
    assert_eq!(replies[2]["ok"], false);
    assert_eq!(replies[3]["ok"], false);
    assert_eq!(replies[4]["result"]["parts"], 1);
}

#[test]
fn each_specialist_accepts_the_underlying_check_input() {
    let mut s = Session::default();
    for (name, x) in [("bar", 0.25), ("other", 0.6)] {
        let part =
            json!({"name":name,"shape":{"type":"box","center":[x,1,2],"size":[0.2,0.01,0.01]}});
        run(&mut s, "put", json!({"part":part})).unwrap();
    }
    let design: Value =
        serde_json::from_str(include_str!("../../examples/cad/solved-slide.json")).unwrap();
    let mut slide: Value =
        serde_json::from_str(include_str!("../../examples/cad/slide-repair.json")).unwrap();
    let motion = &mut slide["motion"];
    motion["joints"][0]["parts"] = json!(["bar"]);
    motion["checks"] = json!([{"kind":"travel","joint":"feed","min":0.056}]);
    let beam = json!({"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min",
        "loads":[{"at":1,"forceN":-10}]});
    let mut bar = beam.clone();
    bar["material"] = json!("aluminum_6061_t6");
    let criteria = json!({"requirements":[{"metric":"parts","min":2}]});
    for (role, op, input) in [
        ("assembly", "detect_interference", json!({})),
        ("cad", "solve_sketch", json!({"design":design})),
        ("manufacturing", "manufacture", json!({})),
        ("materials", "suggest_material", beam),
        ("structural", "simulate_load", bar),
        ("motion", "simulate_motion", json!({"plan":motion})),
        ("review", "review_design", json!({})),
        ("requirements", "verify_requirements", criteria),
    ] {
        let request = json!({"role":role,"input":input,"ifRevision":2});
        let reply = run(&mut s, "spawn_specialist", request).unwrap();
        assert_eq!(reply["report"]["tool"], op);
        assert_eq!(reply["report"]["result"]["revision"], 2);
        assert_eq!(s.revision, 2);
    }
}
