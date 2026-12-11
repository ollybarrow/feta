use super::{command, read_json, receive, reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::{fs, process::Output, thread};

const BRIEF: &str = "Build an Il-76 cargo plane";
const LOFT_ERROR: &str = "loft reverses direction at ring 6";
const JOBS: [&str; 5] = ["engines", "fuselage", "wings", "tail", "glazing"];

fn send(path: &Path, value: &Value) {
    reply(path, &serde_json::to_vec(value).unwrap());
}

fn cowl(last_x: i32) -> Value {
    let rings: Vec<_> = [0, 1, 2, 3, 4, 5, 6, last_x]
        .iter()
        .map(|x| json!({"center":[x,0,0], "radius":[1,1]}))
        .collect();
    json!({"version":1,"name":"Nacelle","parts":[{"name":"IP cowl",
        "shape":{"type":"loft","segments":8,"rings":rings}}]})
}

fn valid_component(id: &str) -> Value {
    json!({"version":1,"name":id,"parts":[{"name":"body",
        "shape":{"type":"box","center":[0,0,0],"size":[1,1,1]}}]})
}

fn answer_accepted((path, request): (PathBuf, Value)) {
    assert!(request.get("correction").is_none());
    let id = request["job"]["id"].as_str().unwrap();
    send(&path, &valid_component(id));
}

fn check_retry(request: &Value, plan: &Value, previous: &Value) {
    assert_eq!(request["role"], "modeler");
    assert_eq!(request["brief"], BRIEF);
    assert_eq!(request["plan"], *plan);
    assert_eq!(request["job"], plan["jobs"][0]);
    assert!(request["schema"].is_object());
    assert_eq!(request["correction"]["previous"], *previous);
    let error = request["correction"]["error"].as_str().unwrap();
    assert!(
        error.contains("IP cowl") && error.contains(LOFT_ERROR),
        "{error}"
    );
}

fn run_team(dir: &Path, repair: bool) -> Output {
    let mut cmd = command(dir, BRIEF);
    let child = thread::spawn(move || cmd.output().unwrap());
    let (planner, request) = receive(dir, 1).pop().unwrap();
    assert_eq!(request["brief"], BRIEF);
    let jobs: Vec<_> = JOBS.iter().map(|id| json!({"id":id,"brief":id})).collect();
    let plan = json!({"name":"Cargo plane","frame":"Metres, +Y up","jobs":jobs});
    send(&planner, &plan);

    let mut workers = receive(dir, 4);
    let index = workers
        .iter()
        .position(|(_, r)| r["job"]["id"] == "engines")
        .unwrap();
    let (engine, _) = workers.swap_remove(index);
    let initial = cowl(5);
    send(&engine, &initial);
    let (retry, request) = receive(dir, 1).pop().unwrap();
    check_retry(&request, &plan, &initial);

    // Hold the repair open. The fifth job must start when any other slot frees.
    answer_accepted(workers.pop().unwrap());
    let (fifth, request) = receive(dir, 1).pop().unwrap();
    assert_eq!(request["job"]["id"], JOBS[4]);
    workers.push((fifth, request));
    workers.into_iter().for_each(answer_accepted);

    if repair {
        send(&retry, &cowl(7));
    } else {
        let still_bad = cowl(4);
        send(&retry, &still_bad);
        let (last, request) = receive(dir, 1).pop().unwrap();
        check_retry(&request, &plan, &still_bad);
        send(&last, &still_bad);
    }
    child.join().unwrap()
}

fn check_status(project: &Path, complete: bool) {
    let status = read_json(project.join("status.json"));
    let expected_state = if complete { "complete" } else { "incomplete" };
    assert_eq!(status["status"], expected_state);
    let jobs = status["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), JOBS.len());
    for id in JOBS {
        let job = jobs.iter().find(|j| j["id"] == id).unwrap();
        let engine_attempts = if complete { 2 } else { 3 };
        let expected_attempts = if id == "engines" { engine_attempts } else { 1 };
        assert_eq!(job["attempts"], expected_attempts);
        if id == "engines" && !complete {
            assert_eq!(job["status"], "failed");
            assert!(job["error"].as_str().unwrap().contains(LOFT_ERROR));
            assert!(!project.join("jobs/engines.json").exists());
        } else {
            assert_eq!(job["status"], "accepted");
            assert!(project.join("jobs").join(format!("{id}.json")).is_file());
        }
    }
}

#[test]
fn fixed_engine_loft_publishes_complete_model_in_plan_order() {
    let temp = tempfile::tempdir().unwrap();
    let result = run_team(temp.path(), true);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let project = temp.path().join("deliverable");
    check_status(&project, true);
    let saved: feta::model::Scene =
        serde_json::from_value(read_json(project.join("jobs/engines.json"))).unwrap();
    let expected: feta::model::Scene = serde_json::from_value(cowl(7)).unwrap();
    assert_eq!(saved, expected);
    let scene = read_json(project.join("scene.json"));
    let parts = scene["parts"].as_array().unwrap();
    assert_eq!(parts.len(), JOBS.len());
    for (part, id) in parts.iter().zip(JOBS) {
        let part_name = part["name"].as_str().unwrap();
        assert!(part_name.starts_with(&format!("{id}/")));
    }
    assert!(fs::read(project.join("model.glb"))
        .unwrap()
        .starts_with(b"glTF"));
}

#[test]
fn exhausted_engine_keeps_other_components_in_incomplete_project() {
    let temp = tempfile::tempdir().unwrap();
    let result = run_team(temp.path(), false);
    assert!(!result.status.success());
    let error: Value = serde_json::from_slice(&result.stderr).unwrap();
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("engines") && message.contains(LOFT_ERROR),
        "{message}"
    );
    let project = fs::read_dir(temp.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|path| path.join("status.json").is_file())
        .unwrap();
    assert!(message.contains(project.file_name().unwrap().to_str().unwrap()));
    assert!(!temp.path().join("deliverable").exists());
    assert!(project.join("plan.json").is_file());
    check_status(&project, false);
    for name in ["model.glb", "preview.png", "scene.json"] {
        assert!(!project.join(name).exists());
    }
}

#[test]
fn malformed_json_and_invalid_scene_return_the_latest_response_to_its_worker() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut cmd = command(dir, BRIEF);
    let child = thread::spawn(move || cmd.output().unwrap());
    let (planner, _) = receive(dir, 1).pop().unwrap();
    let plan = json!({"name":"Plane","frame":"Metres, +Y up","jobs":[
        {"id":"engines","brief":"Nacelles"},{"id":"tail","brief":"Tail"}]});
    send(&planner, &plan);
    let mut jobs = receive(dir, 2);
    let idx = jobs
        .iter()
        .position(|(_, r)| r["job"]["id"] == "engines")
        .unwrap();
    let (engine, _) = jobs.swap_remove(idx);
    answer_accepted(jobs.pop().unwrap());
    reply(&engine, b"{broken");
    let (retry, request) = receive(dir, 1).pop().unwrap();
    assert_eq!(request["correction"]["previous"], "{broken");
    let error = request["correction"]["error"].as_str().unwrap();
    assert!(error.contains("invalid JSON"), "{error}");
    let missing_parts = json!({"version":1,"name":"Engines"});
    send(&retry, &missing_parts);
    let (last, request) = receive(dir, 1).pop().unwrap();
    assert_eq!(request["correction"]["previous"], missing_parts);
    let error = request["correction"]["error"].as_str().unwrap();
    assert!(error.contains("parts"), "{error}");
    send(&last, &cowl(7));
    let result = child.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
