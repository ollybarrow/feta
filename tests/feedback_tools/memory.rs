use super::{close, measurement, CONTEXT};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn server(dir: &Path, messages: &[Value]) -> Vec<Value> {
    let mut process = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("serve")
        .env("FETA_MEMORY_DIR", dir)
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    for message in messages {
        writeln!(process.stdin.as_mut().unwrap(), "{message}").unwrap();
    }
    let result = process.wait_with_output().unwrap();
    assert!(result.status.success());
    let replies: Vec<Value> = String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), messages.len());
    replies
}

#[test]
fn opt_in_memory_survives_restart_and_is_scoped_to_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let first = tmp.path().join("first");
    let second = tmp.path().join("second");
    let trial = json!({"op":"learn_from_feedback","args":{"context":CONTEXT,"measurements":[measurement()],"notes":"tight gauge"}});
    let preview = server(&first, std::slice::from_ref(&trial));
    assert_eq!(preview[0]["result"]["persisted"], false);
    assert!(!first.exists());
    let mut trial = trial;
    trial["args"]["persist"] = json!(true);
    let out = server(
        &first,
        &[
            trial.clone(),
            json!({"op":"learn_from_feedback","args":{"context":CONTEXT,"outcome":"accepted","notes":"Latch test passed","persist":true}}),
            json!({"op":"remember_solution","args":{"title":"Generic","solution":"Check the rail"}}),
        ],
    );
    for (i, reply) in out.iter().enumerate() {
        assert_eq!(
            reply["result"]["id"],
            format!("solution-{}", i + 1),
            "{reply}"
        );
    }
    let search = json!({"op":"retrieve_feedback","args":{"context":CONTEXT,"outcome":"rejected","query":"TIGHT"}});
    let get = json!({"op":"retrieve_feedback","args":{"id":"solution-1"}});
    let replay = json!({"op":"apply_feedback","args":{"id":"solution-1","context":CONTEXT,"parameters":{"width_mm":20}}});
    let mut qualitative = replay.clone();
    qualitative["args"]["id"] = json!("solution-2");
    let read = server(
        &first,
        &[
            search.clone(),
            get.clone(),
            replay,
            qualitative,
            json!({"op":"retrieve_feedback","args":{"id":"solution-3"}}),
            json!({"op":"retrieve_feedback","args":{"id":"solution-1","limit":1}}),
            json!({"op":"retrieve_feedback","args":{}}),
        ],
    );
    assert_eq!(read[0]["result"]["total"], 1);
    assert_eq!(read[0]["result"]["matches"][0]["id"], "solution-1");
    assert_eq!(
        read[1]["result"]["feedback"],
        preview[0]["result"]["feedback"]
    );
    close(&read[2]["result"]["parameters"]["width_mm"], 20.28);
    for item in &read[3..6] {
        assert_eq!(item["ok"], false);
    }
    assert_eq!(read[6]["result"]["total"], 2);
    let isolated = server(&second, &[search, get.clone()]);
    assert_eq!(isolated[0]["result"]["total"], 0);
    assert_eq!(isolated[1]["ok"], false);
    assert!(!second.exists());
    for reply in server(Path::new("off"), &[trial, get]) {
        assert_eq!(reply["ok"], false);
    }
}
