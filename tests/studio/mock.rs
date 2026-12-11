use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

fn arg(args: &[String], name: &str) -> String {
    args[args.iter().position(|a| a == name).unwrap() + 1].clone()
}

fn log(root: &Path, entry: Value) {
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("events.jsonl"))
        .unwrap();
    writeln!(out, "{entry}").unwrap();
}

fn count(root: &Path, role: &str) -> usize {
    fs::read_to_string(root.join("events.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter(|v| v["role"] == role)
        .count()
}

fn author(dir: &Path, size: [usize; 3]) {
    let scene = json!({"version":1,"name":"Studio test","parts":[{"name":"body",
        "shape":{"type":"box","center":[0,0.5,0],"size":size}}]});
    fs::write(dir.join("scene.json"), serde_json::to_vec(&scene).unwrap()).unwrap();
    fs::write(
        dir.join("REBUILD.md"),
        "Run `feta build scene.json -o model.glb`.",
    )
    .unwrap();
}

fn codex(root: &Path, args: &[String], mode: &str) {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let request: Value = serde_json::from_str(input.lines().last().unwrap()).unwrap();
    let role = request["role"].as_str().unwrap();
    let dir = PathBuf::from(arg(args, "-C"));
    let images: Vec<_> = args
        .windows(2)
        .filter(|pair| pair[0] == "--image")
        .map(|pair| pair[1].clone())
        .collect();
    for img in &images {
        assert!(Path::new(img).is_file(), "{img}");
    }
    let sandbox = arg(args, "--sandbox");
    super::measurements::check_permissions(mode, role, args, &request);
    log(
        root,
        json!({"role":role,"images":images,"sandbox":sandbox,"issues":request["issues"],"references":request["references"],"style_reference":request["style_reference"],"counts":request["attachment_counts"],"measurements":request["measurements"]}),
    );
    let answer = match role {
        "surveyor" => {
            assert_eq!(sandbox, "read-only");
            assert!(args.windows(2).any(|p| p == ["--disable", "shell_tool"]));
            assert!(request["views"].as_array().unwrap().is_empty());
            assert!(request["previous_model"].is_null());
            super::measurements::plan(mode, count(root, role))
        }
        "reviewer" => {
            assert_eq!(sandbox, "read-only");
            if mode == "format" && count(root, "reviewer") == 1 {
                fs::write(
                    arg(args, "--output-last-message"),
                    "The geometry looks good.",
                )
                .unwrap();
                return;
            }
            let accept = if mode.starts_with("measure") && mode != "measure-regression" {
                true
            } else {
                mode != "exhaust" && count(root, "reviewer") >= 2
            };
            if mode == "style" {
                let issues = if accept {
                    vec![]
                } else {
                    vec!["The handle protrudes through the shell."]
                };
                json!({"accept":accept,"issues":issues,"notes":["The finish is slightly warmer in this lighting."]})
            } else if accept {
                json!({"accept":true,"issues":[]})
            } else {
                json!({"accept":false,"issues":["The handle protrudes through the shell."]})
            }
        }
        "author" | "finisher" | "repair" => {
            assert_eq!(sandbox, "workspace-write");
            if role == "author" && count(root, role) == 1 {
                assert!(!dir.join("scene.json").exists());
            }
            if role == "repair" {
                assert!(request["issues"]
                    .as_array()
                    .is_some_and(|issues| !issues.is_empty()));
                if !mode.starts_with("measure") && count(root, "repair") == 1 {
                    assert!(input.contains("The handle protrudes through the shell."));
                }
                if mode == "stale-model" {
                    assert!(!dir.join("model.glb").exists());
                } else if mode == "copy-rejected" {
                    let previous = dir.join(request["previous_model"].as_str().unwrap());
                    fs::copy(previous, dir.join("model.glb")).unwrap();
                } else {
                    let number = count(root, "repair");
                    let size = if mode == "measure-regression" && number == 2 {
                        [2, 2, 1] // Fix the height without duplicating the rejected GLB.
                    } else {
                        [2 + number, 1, 1]
                    };
                    author(&dir, size);
                }
            } else {
                author(&dir, [if role == "author" { 1 } else { 2 }, 1, 1]);
            }
            if mode == "measure" && role == "finisher" {
                fs::write(dir.join("measurements.json"), r#"{"checks":[]}"#).unwrap();
            }
            if mode == "native" {
                super::registration::write(&dir, role);
                super::focal::write(&dir, "focal", role);
                // Simulate an arbitrary agent export. Only canonical scene.json may reach review.
                fs::write(dir.join("model.glb"), b"wrong author output").unwrap();
            }
            if mode.starts_with("focal") {
                super::focal::write(&dir, mode, role);
            }
            if matches!(mode, "registration" | "style") {
                super::registration::write(&dir, role);
            }
            json!({"done":true})
        }
        other => panic!("unknown role {other}"),
    };
    fs::write(arg(args, "--output-last-message"), answer.to_string()).unwrap();
}

fn blender(root: &Path, args: &[String], mode: &str) {
    let positions = args.iter().position(|s| s == "--").unwrap();
    let glb = Path::new(&args[positions + 1]);
    let views = Path::new(&args[positions + 2]);
    assert!(args.iter().any(|s| s == "--disable-autoexec"));
    assert!(fs::read(glb).unwrap().starts_with(b"glTF"));
    fs::create_dir_all(views).unwrap();
    log(root, json!({"role":"renderer","views":views}));
    if mode == "stale-view" && count(root, "renderer") >= 3 {
        return;
    }
    let mut image = Vec::new();
    let mut writer = png::Encoder::new(&mut image, 1, 1).write_header().unwrap();
    writer
        .write_image_data(&[count(root, "renderer") as u8])
        .unwrap();
    writer.finish().unwrap();
    for file in [
        "board.png",
        "hero.png",
        "front.png",
        "side.png",
        "detail.png",
    ] {
        fs::write(views.join(file), &image).unwrap();
    }
    if mode.starts_with("focal") {
        super::focal::render(args, views, &image);
    }
    if matches!(mode, "registration" | "style") {
        super::registration::render(root, args, views, &image);
    }
    fs::write(
        views.join("inspection.json"),
        r#"{"mesh_objects":1,"triangles":12,"materials":1,"embedded_images":0,"cameras":{}}"#,
    )
    .unwrap();
}

pub fn run() {
    let root = PathBuf::from(std::env::var_os("FETA_TEST_HOME").unwrap());
    let mode = std::env::var("FETA_TEST_MODE").unwrap();
    let args: Vec<_> = std::env::var("FETA_TEST_ARGS")
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    match std::env::var("FETA_TEST_TOOL").unwrap().as_str() {
        "codex" => codex(&root, &args, &mode),
        "blender" => blender(&root, &args, &mode),
        bad => panic!("unknown tool {bad}"),
    }
}
