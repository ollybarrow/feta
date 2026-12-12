use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Read},
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

fn survey(parallel: bool) -> Value {
    let mut plan = json!({"frame":"Metres, Y up","checks":[{
        "label":"Height","parts":"*","metric":"span","axis":"y",
        "target":1,"tolerance":0.01,"basis":"Brief"
    }]});
    if parallel {
        plan["team"] = json!({"name":"Panels","interfaces":"Join at X = 0","jobs":[
            {"id":"right","brief":"Build panel.right"},
            {"id":"left","brief":"Build panel.left"}
        ]});
    }
    plan
}

pub fn run() {
    let root = PathBuf::from(env::var_os("FETA_TEST_HOME").unwrap());
    let mode = env::var("FETA_TEST_MODE").unwrap();
    let args = env::var("FETA_TEST_ARGS").unwrap();
    if args.lines().any(|arg| arg == "--background") {
        fs::write(root.join("rendering"), "").unwrap();
        thread::sleep(Duration::from_secs(20));
        return;
    }
    let output = args
        .lines()
        .skip_while(|a| *a != "--output-last-message")
        .nth(1)
        .unwrap();
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let task: Value = serde_json::from_str(input.lines().last().unwrap()).unwrap();
    let role = task["role"].as_str().unwrap();
    let id = task["job"]["id"].as_str().unwrap_or(role);
    let n = (1..)
        .find(|n| !root.join(format!("{id}-{n}.json")).exists())
        .unwrap();
    fs::write(root.join(format!("{id}-{n}.json")), task.to_string()).unwrap();
    if n == 1
        && matches!(
            (mode.as_str(), id),
            ("review", "reviewer")
                | ("author", "author")
                | ("components", "left")
                | ("survey", "surveyor")
        )
    {
        // Simulate a slow worker. Redirect should kill this entire process group.
        let start = Instant::now();
        while !root.join("continue").is_file() {
            assert!(start.elapsed().as_secs() < 20, "worker was not stopped");
            thread::sleep(Duration::from_millis(25));
        }
    }
    let answer = match role {
        "surveyor" => survey(mode == "components"),
        "reviewer" => json!({"accept":true,"issues":[]}),
        "author" | "component" => {
            let x = if id == "left" { -0.5 } else { 0.5 };
            let scene = json!({"version":1,"name":"Panels","parts":[{"name":format!("panel.{id}"),
                "shape":{"type":"box","center":[x,0.5,0],"size":[1,1,1]}}]});
            fs::write("scene.json", scene.to_string()).unwrap();
            fs::write("REBUILD.md", "feta build scene.json -o model.glb").unwrap();
            json!({})
        }
        "finisher" => json!({}),
        "repair" => {
            let mut scene: Value =
                serde_json::from_slice(&fs::read("scene.json").unwrap()).unwrap();
            scene["parts"][0]["color"] = json!("#008800");
            scene["parts"][0]["shape"]["size"][1] =
                json!(if mode == "review" && n == 1 { 2 } else { 1 });
            fs::write("scene.json", scene.to_string()).unwrap();
            json!({})
        }
        _ => panic!("unexpected role {role}"),
    };
    fs::write(output, answer.to_string()).unwrap();
}
