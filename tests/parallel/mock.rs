use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

pub fn measurements() -> Value {
    json!({"frame":"Metres, Y up, origin below the seam","checks":[{
        "label":"Panel centers","parts":"panel.*","metric":"center","axis":"x",
        "target":[-0.5,0.5],"tolerance":0.01,"basis":"Two adjacent one metre panels"
    }]})
}

pub fn team() -> Value {
    json!({"name":"Cabinet","interfaces":"Join at X = 0","jobs":[
        {"id":"right","brief":"Build panel.right","weight":1},
        {"id":"left","brief":"Build panel.left","weight":1}
    ]})
}

// Each role or job has its own sequence. No concurrent appends to a shared log.
fn record(root: &Path, key: &str, request: &Value) -> usize {
    for n in 1.. {
        let path = root.join(format!("{key}-{n}.json"));
        if !path.exists() {
            fs::write(path, request.to_string()).unwrap();
            return n;
        }
    }
    unreachable!()
}

// Neither first attempt can return until its peer has also received the prompt.
fn rendezvous(root: &Path, peer: &str) {
    let marker = root.join(format!("{peer}-1.json"));
    let start = Instant::now();
    while !marker.is_file() {
        assert!(start.elapsed() < Duration::from_secs(15), "missing {peer}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn component(root: &Path, mode: &str, task: &Value, cwd: &Path) {
    let id = task["job"]["id"].as_str().unwrap();
    let right = id == "right";
    assert_eq!(task["team"], team());
    let index = if right { 0 } else { 1 };
    assert_eq!(task["job"], team()["jobs"][index]);
    assert_eq!(task["camera_owner"], right);
    assert_eq!(task["budget"]["parts"], 256);
    assert_eq!(cwd, root.join("out/source/components").join(id));
    let n = record(root, id, task);
    if n == 1 {
        assert_eq!(task["issues"], json!([]));
        rendezvous(root, if right { "left" } else { "right" });
    } else {
        assert!(!task["issues"].as_array().unwrap().is_empty());
    }

    let x = match (right, mode) {
        (false, _) => -0.5,
        (true, "repair") => 0.75,
        _ => 0.5,
    };
    let shape = if right && (mode == "exhaust" || (mode == "retry" && n == 1)) {
        // Syntactically valid scene, but its only triangle has zero area.
        json!({"type":"mesh","positions":[[0,0,0],[1,0,0],[2,0,0]],"indices":[0,1,2]})
    } else {
        json!({"type":"box","center":[x,0.5,0],"size":[1,1,1]})
    };
    // Colliding names are discovered only when the two valid scenes are combined.
    let suffix = if mode == "repair" && n == 1 {
        "right"
    } else {
        id
    };
    let mut scene = json!({"version":1,"name":id,
        "parts":[{"name":format!("panel.{suffix}"),"shape":shape}]});
    if right && mode == "retry" && n == 2 {
        // Valid geometry and UVs. Only GLB export decodes the embedded texture.
        scene["parts"][0]["shape"] = json!({
            "type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0]],
            "texcoords":[[0,0],[1,0],[0,1]],"indices":[0,1,2]
        });
        scene["parts"][0]["material"] = json!({"base_color_png":"YWJj"});
    }
    fs::write("scene.json", scene.to_string()).unwrap();
    if right && mode == "retry" && n > 1 {
        fs::write("camera.json", r#"{"detail":{"width":1.25}}"#).unwrap();
    }
}

fn repair(n: usize) {
    let mut scene = super::read("scene.json");
    if n == 1 {
        scene["parts"][0]["shape"]["center"][0] = json!(0.5);
    } else {
        scene["parts"][0]["color"] = json!("#008800");
    }
    fs::write("scene.json", scene.to_string()).unwrap();
}

pub fn run() {
    let root = PathBuf::from(env::var_os("FETA_TEST_HOME").unwrap());
    // The parent deletes its temporary logs when the test unwinds.
    let log = root.join("mock.error");
    std::panic::set_hook(Box::new(move |error| {
        let _ = fs::write(&log, error.to_string());
    }));
    let mode = env::var("FETA_TEST_MODE").unwrap();
    let args = env::var("FETA_TEST_ARGS").unwrap();
    let arg = |flag| args.lines().skip_while(|a| *a != flag).nth(1).unwrap();
    let cwd = env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(cwd, Path::new(arg("-C")).canonicalize().unwrap());
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let task: Value = serde_json::from_str(input.lines().last().unwrap()).unwrap();
    let role = task["role"].as_str().unwrap();
    if role != "surveyor" {
        assert_eq!(task["measurements"], measurements());
    }
    let args: Vec<_> = args.lines().collect();
    for view in task["views"].as_array().unwrap() {
        let path = view.as_str().unwrap();
        assert!(Path::new(path).is_file());
        assert!(args.windows(2).any(|a| a == ["--image", path]));
    }
    let sandbox = arg("--sandbox");
    let answer = match role {
        "surveyor" => {
            assert_eq!(sandbox, "read-only");
            record(&root, role, &task);
            let mut plan = measurements();
            plan["team"] = team();
            plan
        }
        "component" => {
            assert_eq!(sandbox, "workspace-write");
            component(&root, &mode, &task, &cwd);
            json!({"done":true})
        }
        "reviewer" => {
            assert_eq!(sandbox, "read-only");
            assert!(!cwd.starts_with(root.join("out")));
            assert!(task["team"].is_null());
            assert!(task["job"].is_null());
            let n = record(&root, role, &task);
            if mode == "repair" && n == 1 {
                json!({"accept":false,"issues":["Paint the right panel green."]})
            } else {
                json!({"accept":true,"issues":[]})
            }
        }
        "repair" => {
            assert_eq!(sandbox, "workspace-write");
            assert_eq!(cwd, root.join("out/source"));
            repair(record(&root, role, &task));
            json!({"done":true})
        }
        bad => panic!("unexpected role {bad}"),
    };
    fs::write(arg("--output-last-message"), answer.to_string()).unwrap();
}
