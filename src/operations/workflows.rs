//! Operators can opt selected Feta CLI workflows into a trusted local server.
//! Never read the executable name from a request, parse a command string,
//! redirect a worker via arguments, or let child stdout mix with MCP traffic.
use super::{tool, Fault, Session};
use crate::protocol;
use serde_json::{json, Value};
use std::{
    env,
    io::{Read, Seek},
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
    time::{Duration, Instant},
};

const COMMANDS: &[&str] = &[
    "ideas",
    "studio",
    "team",
    "assemble",
    "live",
    "print",
    "electronics",
    "wiring",
    "assembly",
    "disassemble",
    "tolerance",
    "cad",
    "engineer",
    "reverse",
    "understand",
    "manufacture",
    "draw",
    "project",
    "render",
    "preview",
    "animate",
    "parametric",
    "pose",
    "motion",
    "audit",
    "lod",
    "optimize",
    "simplify",
    "build",
    "batch",
    "init",
    "branch",
    "branches",
    "edit",
    "show",
    "log",
    "diff",
    "merge",
    "restore",
    "export",
    "history",
    "inspect",
];

static CLI: OnceLock<PathBuf> = OnceLock::new();

/// Called only by the Feta executable. Library hosts don't implicitly run
/// themselves or another binary on PATH in response to a transport message.
pub fn register_cli() -> std::io::Result<()> {
    let _ = CLI.set(env::current_exe()?);
    Ok(())
}

pub(super) fn enabled() -> Vec<&'static str> {
    if CLI.get().is_none() {
        return Vec::new();
    }
    let list = env::var("FETA_LOCAL_WORKFLOWS").unwrap_or_default();
    COMMANDS
        .iter()
        .copied()
        .filter(|name| list.split(',').any(|v| v.trim() == *name))
        .collect()
}

pub(super) fn descriptors() -> Vec<Value> {
    vec![tool("local_workflow","Run an operator-enabled local Feta workflow with shared filesystem access. Check discover_tools.capabilities.localWorkflows first. Some workflows launch agents or a slicer.",
        json!({"command":{"type":"string","enum":COMMANDS},
            "arguments":{"type":"array","items":{"type":"string"},"maxItems":128,
              "description":"Literal CLI tokens after the command. Use --help for usage where available. No executable or shell strings."}}),&["command","arguments"])]
}

fn output(mut file: std::fs::File) -> Result<Value, Fault> {
    let mut bytes = Vec::new();
    file.rewind()?;
    file.take(protocol::MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > protocol::MAX_INPUT {
        return Err("workflow reply exceeds 8 MiB, use a file output".into());
    }
    Ok(protocol::parse_unique(&bytes)
        .unwrap_or_else(|_| json!({"text":String::from_utf8_lossy(&bytes).trim()})))
}

pub(super) fn run(_: &Session, _: &str, mut args: Value) -> Result<Value, Fault> {
    let name = args["command"]
        .as_str()
        .ok_or("expected a command name")?
        .to_owned();
    if !enabled().contains(&name.as_str()) {
        return Err(Fault{code:"workflow_disabled".into(),message:format!("Local workflow {name:?} is unavailable. Check discover_tools.capabilities.localWorkflows and the host's FETA_LOCAL_WORKFLOWS setting."),report:None});
    }
    let tokens: Vec<String> = serde_json::from_value(args["arguments"].take())?;
    if tokens.len() > 128
        || tokens.iter().any(|v| {
            matches!(v.as_str(), "--" | "--agent-command" | "--blender")
                || v.starts_with("--agent-command=")
                || v.starts_with("--blender=")
        })
    {
        return Err("supply at most 128 arguments without executable overrides".into());
    }
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    let mut child = Command::new(CLI.get().ok_or("no Feta executable installed")?)
        .arg(&name)
        .args(tokens)
        .env_remove("FETA_LOCAL_WORKFLOWS")
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > Duration::from_secs(3600)
            || stdout.metadata()?.len() > protocol::MAX_INPUT as u64
            || stderr.metadata()?.len() > protocol::MAX_INPUT as u64
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err("workflow exceeded one hour or the 8 MiB output limit. Check the output directory before retrying".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let result = output(stdout)?;
    if !status.success() {
        let errors = output(stderr)?;
        return Err(Fault {
            code: "workflow_failed".into(),
            message: errors["error"]["message"]
                .as_str()
                .unwrap_or("Feta workflow failed. See report")
                .to_owned(),
            report: Some(json!({"command":name,"output":result,"errors":errors})),
        });
    }
    Ok(json!({"command":name,"output":result}))
}
