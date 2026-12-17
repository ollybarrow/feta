use super::{fixture, read, BRIEF};
use serde_json::Value;
use std::{env, path::Path, process::Command};

#[test]
fn named_agent_adapters_read_their_native_response_formats() {
    let tmp = fixture();
    for (provider, key) in [("codex", "FETA_CODEX"), ("claude", "FETA_CLAUDE")] {
        let output = Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(tmp.path())
            .env("FETA_TEST_HOME", tmp.path())
            .env(
                key,
                tmp.path()
                    .join(format!("idea worker{}", env::consts::EXE_SUFFIX)),
            )
            .args([
                "ideas", BRIEF, "--count", "2", "--agent", provider, "-o", provider,
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let report = read(tmp.path().join(provider).join("ideas.json"));
        assert_eq!(report["agent"], provider);
        assert_eq!(report["ready"], 2, "{report}");
    }
}

#[test]
fn chat_replies_can_be_collected_offline_into_a_fresh_gallery() {
    let tmp = tempfile::tempdir().unwrap();
    let replies = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/ideas");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(tmp.path())
        .env("FETA_AGENT", "no-such-provider")
        .args(["ideas", "Bedside lamp", "--count", "4", "--collect"])
        .arg(&replies);
    let result = cmd.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
    let project = Path::new(summary["project"].as_str().unwrap());
    assert!(project.starts_with(tmp.path().join("out").canonicalize().unwrap()));
    let report = read(project.join("ideas.json"));
    assert_eq!(report["ready"], 3, "{report}");
    assert_eq!(report["status"], "partial");
    assert_eq!(report["ideas"][3]["status"], "failed");
    assert!(project.join("index.html").is_file());
    assert!(!project.join("agents").exists());
    assert!(!cmd
        .args(["--agent", "claude"])
        .output()
        .unwrap()
        .status
        .success());
}
