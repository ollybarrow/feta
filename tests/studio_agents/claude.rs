use super::{accepted, studio, worker, BRIEF};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::fs;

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
