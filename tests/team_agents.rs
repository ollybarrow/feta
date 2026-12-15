//! Exercise both agent CLIs offline, including the response format and job isolation.
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const RELAY: &str = r##"
use std::{env,fs,io::{self,Read},path::PathBuf};
fn main() {
    let args:Vec<_>=env::args().skip(1).collect();
    let option=|s:&str| &args[args.iter().position(|a|a==s).unwrap()+1];
    let mut input=String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let external=args.first().is_some_and(|a|a=="external");
    if external {
        assert_eq!(args,["external","--agent","literal value"]);
        assert_eq!(input.lines().count(),1);
    }else{
        assert!(input.starts_with("Complete the following Feta worker task."));
        let cwd=env::current_dir().unwrap();
        assert!(cwd.file_name().unwrap().to_str().unwrap().starts_with("feta-team-"));
        assert_eq!(cwd.read_dir().unwrap().count(),0);
    }
    let result=if input.contains(r#""role":"planner""#){
        r#"{"name":"Post","frame":"Metres, Y up","jobs":[{"id":"base","brief":"Base"},{"id":"cap","brief":"Cap"}]}"#
    }else{
        assert!(input.contains(r#""role":"modeler""#));
        r#"{"version":1,"name":"Body","parts":[{"name":"body","shape":{"type":"box","size":[1,1,1]}}]}"#
    };
    if external {
        println!("{result}");
    }else if args[0]=="exec" {
        assert_eq!(env::var("TEAM_MODE").unwrap(),"codex");
        assert_eq!(option("--sandbox"),"read-only");
        assert_eq!(option("--model"),"codex-fixture");
        let path=PathBuf::from(option("--output-last-message"));
        assert_eq!(path.parent().unwrap(),env::current_dir().unwrap());
        fs::write(path,result).unwrap();
    }else{
        assert_eq!(option("--tools"),"");
        assert_eq!(option("--output-format"),"json");
        assert_eq!(option("--model"),"claude-fixture");
        match env::var("TEAM_MODE").unwrap().as_str() {
            "claude"=>println!(r#"{{"type":"result","subtype":"success","is_error":false,"result":{result:?}}}"#),
            "error"=>println!(r#"{{"type":"result","subtype":"error_during_execution","is_error":true,"result":{result:?}}}"#),
            _=>panic!("wrong provider"),
        }
    }
}
"##;

fn relay(dir: &Path) -> PathBuf {
    let src = dir.join("relay.rs");
    let exe = dir.join(format!("test agent{}", env::consts::EXE_SUFFIX));
    fs::write(&src, RELAY).unwrap();
    let result = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg("--edition=2021")
        .arg(src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    exe
}

fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(dir)
        .arg("team")
        .env_remove("FETA_AGENT")
        .env_remove("FETA_AGENT_COMMAND")
        .env_remove("FETA_MODEL")
        .env("FETA_CODEX", dir.join("no-codex"))
        .env("FETA_CLAUDE", dir.join("no-claude"));
    cmd
}

#[test]
fn team_uses_selected_agent_and_preserves_raw_worker_arguments() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let tool = relay(dir);
    let mut codex = cli(dir);
    codex
        .args(["Post", "-o", "default", "--model", "codex-fixture"])
        .env("TEAM_MODE", "codex")
        .env("FETA_CODEX", &tool);
    let mut claude = cli(dir);
    claude
        .args([
            "Post",
            "--agent",
            "claude",
            "--model",
            "claude-fixture",
            "-o",
            "named",
        ])
        .env("TEAM_MODE", "claude")
        .env("FETA_AGENT", "codex")
        .env("FETA_CLAUDE", &tool);
    let mut external = cli(dir);
    external
        .args(["Post", "-o", "raw", "--"])
        .arg(&tool)
        .args(["external", "--agent", "literal value"])
        .env("FETA_AGENT", "unknown");
    for (name, mut cmd) in [("default", codex), ("named", claude), ("raw", external)] {
        let result = cmd.output().unwrap();
        assert!(
            result.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let scene: Value =
            serde_json::from_slice(&fs::read(dir.join(name).join("scene.json")).unwrap()).unwrap();
        assert_eq!(scene["parts"][0]["name"], "base/body");
        assert_eq!(scene["parts"][1]["name"], "cap/body");
    }
    // Even valid JSON in the result field cannot turn a provider error into success.
    let failed = cli(dir)
        .args(["Post", "-o", "rejected", "--model", "claude-fixture"])
        .env("FETA_AGENT", "claude")
        .env("TEAM_MODE", "error")
        .env("FETA_CLAUDE", &tool)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    let fault: Value = serde_json::from_slice(&failed.stderr).unwrap();
    assert!(fault["error"]["message"]
        .as_str()
        .unwrap()
        .contains("planner"));
    assert!(!dir.join("rejected").exists());
}

#[test]
fn rejects_ambiguous_worker_selection_before_creating_output() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for extra in [
        &["--agent", "claude", "--", "worker"][..],
        &["--model", "fixture", "--", "worker"],
        &["--agent", "codex", "--agent", "claude"],
        &["--agent", "unknown"],
        &["--"],
        &["--model"],
    ] {
        let output = cli(dir)
            .args(["Post", "-o", "missing/project"])
            .args(extra)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{extra:?}");
        assert!(!dir.join("missing").exists());
    }
}
