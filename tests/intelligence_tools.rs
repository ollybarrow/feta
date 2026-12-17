//! User memory and the optional worker live outside a scene. Each fixture
//! launches its own server, keeping tests out of the user's home directory.
#[path = "intelligence_tools/memory.rs"]
mod memory;
#[path = "intelligence_tools/specialists.rs"]
mod specialists;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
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
