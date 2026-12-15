//! Test alternate Studio providers with a local executable and real renders.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const BRIEF: &str = "A one metre block";

fn studio(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(root)
        .args(["studio", BRIEF, "-o", "out", "--mode", "sketch"])
        .env("FETA_TEST_HOME", root)
        .env("FETA_CODEX", root.join("no-codex"))
        .env("FETA_CLAUDE", root.join("no-claude"))
        .env_remove("FETA_AGENT_COMMAND")
        .env_remove("FETA_MODEL")
        .env_remove("FETA_AGENT");
    cmd
}

fn worker(root: &Path, claude: bool) -> PathBuf {
    let exe = root.join(format!("mock agent{}", env::consts::EXE_SUFFIX));
    let status = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--edition=2021", "tests/studio_agents/worker.rs", "-o"])
        .arg(&exe)
        .status()
        .unwrap();
    assert!(status.success());
    for (role, reply) in [
        (
            "surveyor",
            json!({"frame":"Y up","checks":[["Height","body","span","y",1,0.001,"brief"]]}),
        ),
        ("author", json!({"done":true})),
        ("reviewer", json!({"accept":true,"issues":[]})),
    ] {
        let message = if claude {
            let mut lines = String::new();
            if role == "reviewer" {
                lines.push_str("{\"type\":\"system\",\"subtype\":\"init\"}\n");
            }
            let result = format!("```json\n{reply}\n```");
            lines.push_str(
                &json!({"type":"result","subtype":"success","is_error":false,"result":result})
                    .to_string(),
            );
            lines
        } else {
            reply.to_string()
        };
        fs::write(root.join(format!("{role}.reply")), format!("{message}\n")).unwrap();
    }
    exe
}

fn accepted(cmd: &mut Command) {
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "accepted");
    assert_eq!(report["calls"], 3);
    for field in ["model", "preview", "audit"] {
        assert!(Path::new(report[field].as_str().unwrap()).is_file());
    }
}

#[test]
fn claude_sketch_delivers_rendered_images_and_limits_tools_by_role() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let exe = worker(root, true);
    accepted(
        studio(root)
            .env("FETA_CLAUDE", exe)
            .env("FETA_AGENT", "codex")
            .args(["--agent", "claude", "--model", "sonnet"]),
    );
    for role in ["surveyor", "author", "reviewer"] {
        let raw = fs::read_to_string(root.join(format!("{role}.args"))).unwrap();
        let args: Vec<_> = raw.split('\n').collect();
        let flag = |name: &str| args[args.iter().position(|a| *a == name).unwrap() + 1];
        for required in [
            "-p",
            "--restricted",
            "--strict-mcp-config",
            "--no-session-persistence",
        ] {
            assert!(args.contains(&required), "{role} missing {required}: {raw}");
        }
        assert_eq!(flag("--model"), "sonnet");
        if role == "author" {
            let tools: Vec<_> = flag("--tools").split(',').collect();
            for tool in ["Read", "Write", "Edit"] {
                assert!(tools.contains(&tool));
            }
            assert!(!tools.contains(&"Bash"));
        } else {
            assert_eq!(flag("--tools"), "");
        }
        let input = fs::read_to_string(root.join(format!("{role}.stdin"))).unwrap();
        let text = if role == "reviewer" {
            assert_eq!(flag("--input-format"), "stream-json");
            assert_eq!(flag("--output-format"), "stream-json");
            assert!(args.contains(&"--verbose"));
            let request: Value = serde_json::from_str(&input).unwrap();
            assert_eq!(request["type"], "user");
            assert_eq!(request["message"]["role"], "user");
            let blocks = request["message"]["content"].as_array().unwrap();
            let images: Vec<_> = blocks.iter().filter(|b| b["type"] == "image").collect();
            assert_eq!(images.len(), 3);
            for block in images {
                let source = &block["source"];
                assert_eq!(source["type"], "base64");
                assert_eq!(source["media_type"], "image/png");
                let image = STANDARD.decode(source["data"].as_str().unwrap()).unwrap();
                assert!(image.starts_with(b"\x89PNG\r\n\x1a\n"));
            }
            blocks.iter().find(|b| b["type"] == "text").unwrap()["text"]
                .as_str()
                .unwrap()
                .to_owned()
        } else {
            assert_eq!(flag("--output-format"), "json");
            input
        };
        let task: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
        assert_eq!(task["role"], role);
        assert_eq!(task["brief"], BRIEF);
    }
}

#[test]
fn custom_agent_receives_one_json_request_per_role_with_reference_and_view_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let exe = worker(root, false);
    let image = png::Encoder::new(fs::File::create(root.join("reference.png")).unwrap(), 1, 1);
    image
        .write_header()
        .unwrap()
        .write_image_data(&[128])
        .unwrap();
    accepted(studio(root).arg("--agent-command").arg(exe).args([
        "--model",
        "local",
        "--reference",
        "reference.png",
    ]));
    for role in ["surveyor", "author", "reviewer"] {
        let input = fs::read_to_string(root.join(format!("{role}.stdin"))).unwrap();
        assert_eq!(input.lines().count(), 1);
        let request: Value = serde_json::from_str(&input).unwrap();
        assert_eq!(request["version"], 1);
        assert_eq!(request["role"], role);
        assert_eq!(request["model"], "local");
        assert_eq!(request["task"]["brief"], BRIEF);
        assert!(!request["prompt"].as_str().unwrap().is_empty());
        assert_eq!(
            request["access"],
            if role == "author" {
                "workspace-write"
            } else {
                "read-only"
            }
        );
        let paths = request["images"].as_array().unwrap();
        assert_eq!(paths.len(), if role == "reviewer" { 4 } else { 1 });
        assert_eq!(paths[0], request["task"]["references"][0]);
        assert_eq!(&paths[1..], request["task"]["views"].as_array().unwrap());
        assert!(paths
            .iter()
            .all(|p| Path::new(p.as_str().unwrap()).is_file()));
    }
}

#[test]
fn claude_error_cannot_publish_even_when_the_agent_wrote_a_valid_scene() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let exe = worker(root, true);
    let error = json!({"type":"result","subtype":"error_during_execution","is_error":true,
                       "result":"Failed after writing the model"});
    fs::write(root.join("author.reply"), error.to_string()).unwrap();
    let output = studio(root)
        .env("FETA_AGENT", "claude")
        .env("FETA_CLAUDE", exe)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(root.join("out/source/scene.json").is_file());
    assert!(!root.join("reviewer.stdin").exists());
    assert!(!root.join("out/model.glb").exists());
}

#[test]
fn invalid_provider_selection_does_not_create_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    // Use existing binaries so this cannot pass solely on executable lookup.
    let exe = env!("CARGO_BIN_EXE_feta");
    for flags in [
        &["--agent", "unknown"][..],
        &["--agent", "claude", "--agent-command", exe],
    ] {
        let output = studio(tmp.path())
            .env("FETA_CLAUDE", exe)
            .args(flags)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!tmp.path().join("out").exists());
    }
}
