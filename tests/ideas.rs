//! Offline idea workers return one scene each. Feta builds the real artifacts.
#[path = "ideas/adapters.rs"]
mod adapters;

use serde_json::{json, Value};
use std::{collections::HashSet, env, fs, path::Path, process::Command};

const BRIEF: &str = "A display stand <script>brief()</script>";

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let status = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .current_dir(root)
        .arg("--edition=2021")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ideas/worker.rs"))
        .arg("-o")
        .arg(format!("idea worker{}", env::consts::EXE_SUFFIX))
        .status()
        .unwrap();
    assert!(status.success());
    for width in 1..=3 {
        let reply = json!({
            "title":format!("Stand {width}"),"concept":"Flat <script>agent()</script> deck",
            "tradeoff":"Needs a deeper base",
            "scene":{"version":1,"name":"Stand","parts":[
                {"name":"deck","shape":{"type":"box","size":[width,0.1,0.5]}}
            ]}
        });
        fs::write(root.join(format!("{width:02}.reply")), reply.to_string()).unwrap();
    }
    tmp
}

fn ideas(root: &Path, command: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(root)
        .env("FETA_TEST_HOME", root)
        .env_remove("FETA_TEST_BARRIER")
        .env_remove("FETA_TEST_STALL")
        .args([
            command,
            BRIEF,
            "-o",
            "out",
            "--model",
            "local",
            "--agent-command",
        ])
        .arg(root.join(format!("idea worker{}", env::consts::EXE_SUFFIX)));
    cmd
}

fn read(file: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

#[test]
fn three_independent_workers_run_together_and_publish_editable_prototypes() {
    let tmp = fixture();
    let root = tmp.path();
    let out = root.join("out");
    let result = ideas(root, "/ideas")
        .env("FETA_TEST_BARRIER", "1")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = read(out.join("ideas.json"));
    assert_eq!(report["status"], "complete", "{report}");
    assert_eq!(report["brief"], BRIEF);
    assert_eq!(report["ideas"].as_array().unwrap().len(), 3);
    let mut directions = HashSet::new();
    let mut directories = HashSet::new();
    for (index, id) in ["01", "02", "03"].iter().enumerate() {
        let request = read(root.join(format!("{id}.stdin")));
        assert_eq!(request["version"], 1);
        assert_eq!(request["role"], "idea");
        assert_eq!(request["access"], "read-only");
        assert_eq!(request["model"], "local");
        assert_eq!(request["task"]["brief"], BRIEF);
        assert!(directories.insert(fs::read(root.join(format!("{id}.cwd"))).unwrap()));
        let item = &report["ideas"][index];
        assert_eq!(item["id"], *id);
        assert_eq!(item["status"], "ready");
        assert_eq!(item["direction"], request["task"]["direction"]);
        assert!(directions.insert(item["direction"].as_str().unwrap()));
        for (field, name) in [
            ("scene", "scene.json"),
            ("model", "model.glb"),
            ("preview", "preview.png"),
        ] {
            assert_eq!(item[field], format!("{id}/{name}"));
        }
        let dir = out.join(id);
        let session = feta::operations::read_scene(&dir.join("scene.json")).unwrap();
        assert_eq!(session.summary()["parts"], 1);
        assert_eq!(
            fs::read(dir.join("model.glb")).unwrap(),
            feta::glb::packed(&session.meshes()).unwrap()
        );
        let image = fs::read(dir.join("preview.png")).unwrap();
        let reader = png::Decoder::new(&image[..]).read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (512, 512));
    }
    let page = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(page.contains("Stand 1") && page.contains("03/model.glb"));
    assert!(!page.contains("<script>brief()") && !page.contains("<script>agent()"));
}

#[test]
fn one_invalid_answer_preserves_the_other_prototype_and_rejects_overwrites() {
    let tmp = fixture();
    let root = tmp.path();
    fs::write(root.join("02.reply"), "not JSON").unwrap();
    let mut cli = ideas(root, "*/ideas");
    cli.args(["--count", "2"]);
    assert!(cli.output().unwrap().status.success());
    let report = read(root.join("out/ideas.json"));
    assert_eq!(report["status"], "partial", "{report}");
    assert_eq!(report["ideas"].as_array().unwrap().len(), 2);
    assert_eq!(report["ideas"][1]["status"], "failed");
    assert!(report["ideas"][1]["error"].is_string());
    assert!(root.join("out/01/model.glb").is_file());
    assert!(!root.join("out/02/model.glb").exists());
    fs::remove_file(root.join("01.stdin")).unwrap();
    assert!(!cli.output().unwrap().status.success());
    assert!(!root.join("01.stdin").exists());
    assert_eq!(read(root.join("out/ideas.json")), report);
}

#[test]
fn invalid_geometry_and_stalled_worker_produce_failure_diagnostics() {
    let tmp = fixture();
    let root = tmp.path();
    let mut reply = read(root.join("01.reply"));
    reply["scene"]["parts"][0]["shape"]["size"] = json!([-1, 1, 1]);
    fs::write(root.join("01.reply"), reply.to_string()).unwrap();
    let result = ideas(root, "ideas")
        .env("FETA_TEST_STALL", "1")
        .args(["--count", "2", "--max-seconds", "1"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let report = read(root.join("out/ideas.json"));
    assert_eq!(report["status"], "failed");
    assert_eq!(report["ideas"].as_array().unwrap().len(), 2);
    for item in report["ideas"].as_array().unwrap() {
        assert_eq!(item["status"], "failed");
        assert!(!item["error"].as_str().unwrap().is_empty());
    }
    assert!(!root.join("out/01/model.glb").exists());
}

#[test]
fn invalid_arguments_do_not_start_a_project() {
    let tmp = fixture();
    for args in [
        ["--count", "1"],
        ["--count", "5"],
        ["--max-seconds", "0"],
        ["--agent", "claude"],
    ] {
        let result = ideas(tmp.path(), "ideas").args(args).output().unwrap();
        assert!(!result.status.success(), "{args:?}");
        assert!(!tmp.path().join("out").exists());
        assert!(!tmp.path().join("01.stdin").exists());
    }
}
