//! Exercise real process boundaries without contacting GitHub.
use serde_json::{json, Value};
use std::process::Command;
#[cfg(unix)]
use std::{io::Write, process::Stdio};

fn cli(args: &[&str], setting: &str) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(args)
        .env("FETA_UPDATE_CHECK", setting)
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn offline_and_disabled_checks_never_fail_startup() {
    let result = cli(&["check-update"], "off");
    assert_eq!(result["status"], "disabled");
    assert_eq!(cli(&["check-update", "--hook"], "0"), json!({}));
    #[cfg(unix)]
    {
        let unavailable = cli(&["check-update"], "1");
        assert_eq!(unavailable["status"], "unavailable");
        assert!(unavailable["update_available"].is_null());
    }
}

#[test]
fn chat_clients_declare_session_start_hooks() {
    for config in [
        include_str!("../.claude/settings.json"),
        include_str!("../.codex/hooks.json"),
        include_str!("../.gemini/settings.json"),
    ] {
        let cfg: Value = serde_json::from_str(config).unwrap();
        let hook = &cfg["hooks"]["SessionStart"][0]["hooks"][0];
        assert_eq!(hook["type"], "command");
        assert!(hook["command"]
            .as_str()
            .unwrap()
            .contains("scripts/chat-start.sh"));
    }
}

#[cfg(unix)]
#[test]
fn checks_once_per_connection_and_allows_rechecks_in_a_reused_session() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    let curl = root.path().join("curl");
    let calls = root.path().join("checks");
    fs::write(
        &curl,
        r#"#!/bin/sh
for url do :; done
case "$url" in
  https://api.github.com/repos/ollybarrow/feta/releases/latest)
    echo checked >>"$CALLS"
    echo '{"tag_name":"v99.8.7","body":"untrusted release content"}' ;;
  https://api.github.com/repos/ollybarrow/feta/commits/main)
    echo 1234567890123456789012345678901234567890 ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let invoke = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
        cmd.args(args)
            .env("CALLS", &calls)
            .env("FETA_UPDATE_CHECK", "1")
            .env("PATH", root.path());
        cmd
    };
    let hook = invoke(&["check-update", "--hook"]).output().unwrap();
    let v: Value = serde_json::from_slice(&hook.stdout).unwrap();
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "SessionStart");
    assert!(v["systemMessage"].as_str().unwrap().contains("99.8.7"));
    for flags in [&["mcp"][..], &["mcp", "--compact"]] {
        let mut p = invoke(flags)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        {
            let input = p.stdin.as_mut().unwrap();
            for request in [
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check_update","arguments":{}}}),
                json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"inspect","arguments":{}}}),
            ] {
                writeln!(input, "{request}").unwrap();
            }
        }
        let out = p.wait_with_output().unwrap();
        let data = String::from_utf8(out.stdout).unwrap();
        assert!(!data.contains("untrusted release content"));
        let replies: Vec<Value> = data
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(replies[0]["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("99.8.7"));
        assert_eq!(
            replies[2]["result"]["structuredContent"]["update_available"],
            true
        );
        assert_eq!(replies[3]["result"]["structuredContent"]["revision"], 0);
    }
    assert_eq!(fs::read_to_string(calls).unwrap().lines().count(), 5);
}

#[cfg(unix)]
#[test]
fn project_hooks_work_from_subdirectories_and_skip_worker_chats() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Feta source");
    let sub = root.join("src");
    fs::create_dir_all(&sub).unwrap();
    let init = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&root)
        .status();
    if matches!(init, Err(ref e) if e.kind() == std::io::ErrorKind::NotFound) {
        return;
    }
    assert!(init.unwrap().success());
    fs::create_dir(root.join("scripts")).unwrap();
    fs::write(
        root.join("scripts/chat-start.sh"),
        include_str!("../scripts/chat-start.sh"),
    )
    .unwrap();
    fs::create_dir_all(root.join("target/release")).unwrap();
    let fake = root.join("target/release/feta");
    fs::write(
        &fake,
        r#"#!/bin/sh
[ "$*" = "check-update --hook" ] || exit 1
echo '{"called": true}'
"#,
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    for config in [
        include_str!("../.claude/settings.json"),
        include_str!("../.codex/hooks.json"),
        include_str!("../.gemini/settings.json"),
    ] {
        let cfg: Value = serde_json::from_str(config).unwrap();
        let hook = &cfg["hooks"]["SessionStart"][0];
        if let Some(matcher) = hook["matcher"].as_str() {
            for kind in ["startup", "clear", "fork"] {
                assert!(matcher.split('|').any(|k| k == kind));
            }
        }
        for (enabled, child, expected) in [
            ("1", "0", json!({"called":true})),
            ("0", "0", json!({})),
            ("1", "1", json!({})),
        ] {
            let out = Command::new("sh")
                .current_dir(&sub)
                .arg("-c")
                .arg(hook["hooks"][0]["command"].as_str().unwrap())
                .env("CLAUDE_PROJECT_DIR", &sub)
                .env("GEMINI_PROJECT_DIR", &root)
                .env("FETA_UPDATE_CHECK", enabled)
                .env("FETA_AGENT_CHILD", child)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(
                serde_json::from_slice::<Value>(&out.stdout).unwrap(),
                expected
            );
        }
    }
}
