// The relay runs this in the same isolated workspaces as real Studio agents.
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

fn artist(home: &Path, mode: &str, role: &str, input: &str) {
    let source = env::current_dir().unwrap();
    let name = source
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    if mode == "peers" && role == "author" {
        fs::write(home.join(name), input).unwrap();
        let start = Instant::now();
        while !home.join("01").exists() || !home.join("02").exists() {
            assert!(start.elapsed() < Duration::from_secs(12));
            thread::sleep(Duration::from_millis(20));
        }
    }
    if input.contains("Refine this approved design") {
        if mode == "plateau" {
            assert!(input.contains("Soft highlights"));
        }
        fs::copy("scene.json", home.join(format!("seed-{name}.json"))).unwrap();
    }
    let n = if mode == "same" {
        1
    } else {
        name.parse::<usize>().unwrap_or(1)
    };
    let scene = json!({"version":1,"name":"Test design","parts":[{"name":"body",
        "shape":{"type":"box","center":[0,0.5,0],"size":[n,1,1]}}]});
    fs::write("scene.json", scene.to_string()).unwrap();
    fs::write("REBUILD.md", "Run feta build scene.json -o model.glb.").unwrap();
}

fn decide(mode: &str, task: &Value, args: &str) -> Value {
    let views = task["views"].as_array().unwrap();
    assert_eq!(views.len(), 6);
    let paths: Vec<_> = args.lines().collect();
    for image in views {
        let path = image.as_str().unwrap();
        assert!(paths.windows(2).any(|p| p == ["--image", path]));
        assert_eq!(&fs::read(path).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    }
    assert_eq!(task["brief"], "A blue display case");
    assert!(paths.windows(2).any(|p| p == ["--disable", "shell_tool"]));
    assert!(paths.windows(2).any(|p| p == ["--sandbox", "read-only"]));
    if mode == "redirect" && task["redirects"].is_null() {
        let home = PathBuf::from(env::var_os("FETA_TEST_HOME").unwrap());
        let status = std::process::Command::new(env!("CARGO_BIN_EXE_feta"))
            .arg("live")
            .arg(home.join("out"))
            .args(["redirect", "Use round handles"])
            .status()
            .unwrap();
        assert!(status.success());
    }
    if mode == "invalid" {
        return json!({"winner":"C","reason":"invalid candidate"});
    }
    let right = Path::new(views[3].as_str().unwrap());
    let choose_b = mode != "plateau" || right.ancestors().any(|p| p.ends_with("02"));
    json!({"winner":if choose_b {"B"} else {"tie"},
        "reason":"Side view shows the width of the blue case.",
        "refinements":["Soft highlights along the edges."]})
}

pub(super) fn run() {
    let home = PathBuf::from(env::var_os("FETA_TEST_HOME").unwrap());
    let path = home.join("mock.error");
    std::panic::set_hook(Box::new(move |error| {
        fs::write(&path, error.to_string()).unwrap();
    }));
    let mode = env::var("FETA_TEST_MODE").unwrap();
    let args = env::var("FETA_TEST_ARGS").unwrap();
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let task: Value = serde_json::from_str(input.lines().last().unwrap()).unwrap();
    let role = task["role"].as_str().unwrap();
    let calls = home.join("calls");
    let marker = tempfile::NamedTempFile::new_in(calls).unwrap();
    fs::write(marker.path(), role).unwrap();
    marker.keep().unwrap();
    if mode == "timeout" {
        thread::sleep(Duration::from_secs(15));
    }
    let pressure = task["views"][0].as_str().is_some_and(|view| {
        Path::new(view)
            .ancestors()
            .any(|p| p.ends_with("03") || p.ends_with("04"))
    });
    let response = match role {
        "surveyor" if mode == "teams" => json!({
            "frame":"Y up","checks":[["Panels","panel.*","count",null,2,0,"brief"]],
            "team":{"name":"Display case","interfaces":"Join at x=0","jobs":[
                {"id":"left","brief":"Left panel"},{"id":"right","brief":"Right panel"}
            ]}
        }),
        "component" => {
            let source = env::current_dir().unwrap();
            let candidate = source.ancestors().nth(3).unwrap();
            let depth = if candidate.ends_with("01") { 1 } else { 2 };
            let id = task["job"]["id"].as_str().unwrap();
            let x = if id == "left" { -0.5 } else { 0.5 };
            let scene = json!({"version":1,"name":"Display case","parts":[{"name":format!("panel.{id}"),
                "shape":{"type":"box","center":[x,0.5,0],"size":[1,1,depth]}}]});
            fs::write("scene.json", scene.to_string()).unwrap();
            json!({"done":true})
        }
        "surveyor" => json!({"frame":"Y up","checks":[
            ["Height", "body", "span", "y", 1, 0.001, "brief"]
        ]}),
        "author" | "finisher" | "repair" => {
            artist(&home, &mode, role, &input);
            json!({"done":true})
        }
        "reviewer" if mode == "pressure" && pressure => {
            json!({"accept":false,"issues":["Corners need rounding."]})
        }
        "reviewer" => json!({"accept":true,"issues":[]}),
        "judge" => decide(&mode, &task, &args),
        _ => panic!("unexpected role {role}"),
    };
    let output = args
        .lines()
        .skip_while(|a| *a != "--output-last-message")
        .nth(1)
        .unwrap();
    fs::write(output, response.to_string()).unwrap();
}
