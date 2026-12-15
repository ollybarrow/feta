use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn config(dir: &Path, args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(["mcp", "config"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{args:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    if success {
        assert!(output.stderr.is_empty());
        serde_json::from_slice(&output.stdout).unwrap()
    } else {
        assert!(output.stdout.is_empty());
        serde_json::from_slice(&output.stderr).unwrap()
    }
}

#[test]
fn local_configs_use_the_invoked_binary_and_leave_settings_alone() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join(".mcp.json"), b"existing").unwrap();
    for name in [
        "claude",
        "claude-code",
        "claude-desktop",
        "cursor",
        "gemini",
        "vscode",
    ] {
        let value = config(root, &[name], true);
        let key = if name == "vscode" {
            "servers"
        } else {
            "mcpServers"
        };
        assert_eq!(value.as_object().unwrap().len(), 1);
        let entry = &value[key]["feta"];
        if name == "vscode" {
            assert_eq!(entry["type"], "stdio");
        }
        let exe = Path::new(entry["command"].as_str().unwrap());
        assert!(exe.is_absolute());
        assert_eq!(
            exe.canonicalize().unwrap(),
            Path::new(env!("CARGO_BIN_EXE_feta"))
                .canonicalize()
                .unwrap()
        );
        assert_eq!(entry["args"], json!(["mcp"]));
    }
    let codex = config(root, &["codex", "--compact"], true);
    let claude = config(root, &["claude", "--compact"], true);
    let quoted = &claude["mcpServers"]["feta"]["command"];
    assert_eq!(
        codex["toml"],
        format!("[mcp_servers.feta]\ncommand = {quoted}\nargs = [\"mcp\",\"--compact\"]\n")
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    assert_eq!(fs::read(root.join(".mcp.json")).unwrap(), b"existing");
}

#[test]
fn generated_compact_command_reaches_an_mcp_server() {
    let temp = tempfile::tempdir().unwrap();
    let value = config(temp.path(), &["claude-code", "--compact"], true);
    let entry = &value["mcpServers"]["feta"];
    assert_eq!(entry["args"], json!(["mcp", "--compact"]));
    let args = entry["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap());
    let mut child = Command::new(entry["command"].as_str().unwrap())
        .args(args)
        .current_dir(temp.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","method":"ping","id":1})
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply, json!({"jsonrpc":"2.0","result":{},"id":1}));
}

#[test]
fn config_help_and_invalid_inputs_are_unambiguous() {
    let temp = tempfile::tempdir().unwrap();
    let help = config(temp.path(), &[], true);
    assert_eq!(help["clients"]["claude-code"], ".mcp.json");
    assert_eq!(help, config(temp.path(), &["--help"], true));
    for args in [
        &["unknown"][..],
        &["claude", "extra"],
        &["cursor", "--compact", "--compact"],
    ] {
        let failed = config(temp.path(), args, false);
        assert_eq!(failed["error"]["code"], "invalid_request");
    }
}
