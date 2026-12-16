//! User memory and the optional worker live outside a scene. Each fixture
//! launches its own server, keeping tests out of the user's home directory.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn block() -> Value {
    json!({"name":"rail","shape":{"type":"box","size":[0.1,0.02,0.03]}})
}

fn server(dir: &Path, worker: Option<&Path>, messages: &[Value]) -> Vec<Value> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.arg("serve")
        .env("FETA_MEMORY_DIR", dir)
        .env_remove("FETA_SPECIALIST_WORKER")
        .env("FETA_UPDATE_CHECK", "0");
    if let Some(path) = worker {
        cmd.env("FETA_SPECIALIST_WORKER", path);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for msg in messages {
        writeln!(input, "{msg}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let lines = String::from_utf8(out.stdout).unwrap();
    let replies: Vec<Value> = lines
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), messages.len());
    replies
}

#[test]
fn plans_order_dependencies_and_respect_explicit_scope() {
    let mut s = Session::default();
    let args = json!({"brief":"3D-printable hinged laptop stand",
        "requirements":["Carry 5 kg","Do not exceed 200 g"]});
    let plan = run(&mut s, "plan_design", args.clone()).unwrap();
    assert_eq!(plan["requirements"], args["requirements"]);
    assert!(plan["inferredDomains"].as_bool().unwrap());
    let mut ids = BTreeSet::new();
    for step in plan["steps"].as_array().unwrap() {
        for dep in step["dependsOn"].as_array().unwrap() {
            assert!(ids.contains(dep.as_str().unwrap()));
        }
        assert!(ids.insert(step["id"].as_str().unwrap()));
    }
    for key in [
        "assembly",
        "motion",
        "printing",
        "structural",
        "review",
        "deliver",
    ] {
        assert!(ids.contains(key));
    }
    let plan = run(
        &mut s,
        "plan_design",
        json!({"brief":"Test assembly","domains":["rendering"]}),
    )
    .unwrap();
    assert_eq!(plan["inferredDomains"], false);
    assert_eq!(plan["steps"].as_array().unwrap().len(), 4);
    assert!(plan["steps"][3]["goal"]
        .as_str()
        .unwrap()
        .contains("lighting"));
    for args in [
        json!({"brief":"  "}),
        json!({"brief":"a","domains":["bad"]}),
        json!({"brief":"a","domains":["motion","motion"]}),
    ] {
        assert!(run(&mut s, "plan_design", args).is_err());
    }
    assert_eq!(s.revision, 0);
}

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

#[test]
fn memory_search_is_ranked_separate_and_explicit() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path();
    let save = json!({"op":"remember_solution","args":{"title":"Slide clearance","solution":"Move the stop by 2 mm",
            "payload":{"stop":47},"tags":["Rail","repair"],"includeScene":true,"ifRevision":1}});
    let results = server(
        root,
        None,
        &[
            json!({"op":"put","args":{"part":block()}}),
            save,
            json!({"op":"remember_solution","args":{"title":"Another","solution":"Improve slide clearance","tags":["rail","repair"]}}),
        ],
    );
    let id = &results[1]["result"]["id"];
    assert_eq!(id, "solution-1");
    assert_eq!(results[2]["result"]["revision"], 1);
    let replies = server(
        root,
        None,
        &[
            json!({"op":"retrieve_designs","args":{"query":"SLIDE clearance","tags":["RAIL"],"limit":1}}),
            json!({"op":"retrieve_designs","args":{"id":id}}),
            json!({"op":"retrieve_designs","args":{"id":"solution-2"}}),
            json!({"op":"retrieve_designs","args":{"tags":["rail","missing"]}}),
            json!({"op":"inspect"}),
        ],
    );
    let ranked = &replies[0]["result"];
    assert_eq!(ranked["total"], 2);
    assert_eq!(ranked["matches"].as_array().unwrap().len(), 1);
    assert_eq!(&ranked["matches"][0]["id"], id);
    assert!(ranked["matches"][0].get("scene").is_none());
    let full = &replies[1]["result"];
    assert_eq!(full["payload"]["stop"], 47);
    assert_eq!(full["scene"]["parts"][0]["name"], "rail");
    assert_eq!(full["sourceRevision"], 1);
    assert_eq!(full["revision"], 0);
    assert!(replies[2]["result"].get("scene").is_none());
    assert_eq!(replies[3]["result"]["total"], 0);
    assert_eq!(replies[4]["result"]["parts"], 0);

    let second = root.join("separate");
    let other = server(&second, None, &[json!({"op":"retrieve_designs"})]);
    assert_eq!(other[0]["result"]["total"], 0);
    assert!(!second.exists());
}

#[test]
fn invalid_requests_do_not_write_or_read_arbitrary_files() {
    let dir = tempfile::tempdir().unwrap();
    let msgs = [
        json!({"op":"remember_solution","args":{"title":"Bad","solution":"test","ifRevision":42}}),
        json!({"op":"remember_solution","args":{"title":"Bad","solution":"","path":"x"}}),
        json!({"op":"remember_solution","args":{"title":"Bad","solution":"test","tags":["A","a"]}}),
        json!({"op":"remember_solution","args":{"title":"Big","solution":"a","payload":{"sample":"a".repeat(2<<20)}}}),
        json!({"op":"retrieve_designs","args":{"id":"../solution-1"}}),
        json!({"op":"retrieve_designs","args":{"id":"solution-1","limit":1}}),
        json!({"op":"retrieve_designs","args":{"query":" "}}),
        json!({"op":"retrieve_designs","args":{"limit":21}}),
        json!({"op":"spawn_specialist","args":{"role":"review","backend":"worker","task":"Review the design"}}),
    ];
    let replies = server(dir.path(), None, &msgs);
    assert!(replies.iter().all(|r| r["ok"] == false), "{replies:?}");
    assert_eq!(replies[0]["error"]["code"], "revision_conflict");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let disabled = server(Path::new("off"), None, &[json!({"op":"retrieve_designs"})]);
    assert!(disabled[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("disabled"));
}

#[test]
fn concurrent_writers_publish_distinct_complete_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::thread::scope(|scope| {
        for i in 0..6 {
            scope.spawn(move || {
                let args = json!({"title":format!("Design {i}"),"solution":"Saved"});
                let msg = json!({"op":"remember_solution","args":args});
                let reply = server(root, None, &[msg]);
                assert_eq!(reply[0]["ok"], true);
            });
        }
    });
    let replies = server(
        root,
        None,
        &[json!({"op":"retrieve_designs","args":{"limit":10}})],
    );
    let results = &replies[0]["result"];
    assert_eq!(results["total"], 6);
    assert_eq!(results["skipped"], 0);
    let titles: BTreeSet<_> = results["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles.len(), 6);
}

#[cfg(unix)]
#[test]
fn memory_does_not_follow_links_to_foreign_records() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = root.join("solutions-v1");
    let foreign = root.join("foreign");
    fs::create_dir(&foreign).unwrap();
    let save = json!({"op":"remember_solution","args":{"title":"Saved","solution":"Stored"}});
    symlink(&foreign, &store).unwrap();
    assert_eq!(server(root, None, &[save])[0]["ok"], false);
    assert_eq!(fs::read_dir(&foreign).unwrap().count(), 0);
    fs::remove_file(&store).unwrap();
    fs::create_dir(&store).unwrap();
    fs::write(foreign.join("secret"), "hello").unwrap();
    symlink(foreign.join("secret"), store.join("solution-1.jsonl")).unwrap();
    let messages = [
        json!({"op":"retrieve_designs"}),
        json!({"op":"retrieve_designs","args":{"id":"solution-1"}}),
    ];
    let replies = server(root, None, &messages);
    assert_eq!(replies[0]["result"]["skipped"], 1);
    assert_eq!(replies[1]["ok"], false);
}

#[cfg(unix)]
#[test]
fn operator_selected_worker_receives_data_and_cannot_apply_commands() {
    use std::os::unix::fs::PermissionsExt;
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
        serde_json::from_str(include_str!("../examples/cad/solved-slide.json")).unwrap();
    let mut slide: Value =
        serde_json::from_str(include_str!("../examples/cad/slide-repair.json")).unwrap();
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
