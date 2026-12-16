use super::{text, Fault, Session};
use crate::{operations, protocol};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env,
    io::{Read, Seek, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

// Each entry is a pure operation with no file or subprocess controls. Keep
// these fixed even if the general tool catalog grows to include more actions.
pub(super) const ROLES: &[(&str, &str)] = &[
    ("geometry", "inspect_geometry"),
    ("assembly", "detect_interference"),
    ("cad", "solve_sketch"),
    ("manufacturing", "manufacture"),
    ("structural", "simulate_load"),
    ("materials", "suggest_material"),
    ("motion", "simulate_motion"),
    ("review", "review_design"),
    ("requirements", "verify_requirements"),
];

pub(super) fn mapping() -> String {
    ROLES
        .iter()
        .map(|(role, op)| format!("{role} uses {op}"))
        .collect::<Vec<_>>()
        .join(". ")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    role: String,
    backend: Option<String>,
    input: Option<Value>,
    task: Option<String>,
}

pub(super) fn run(s: &Session, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let op = ROLES
        .iter()
        .find_map(|&(role, op)| (role == req.role).then_some(op))
        .ok_or("unknown specialist role")?;
    let input = req.input.unwrap_or_else(|| json!({}));
    let fields = input
        .as_object()
        .ok_or("specialist input must be an object")?;
    let backend = req.backend.as_deref().unwrap_or("builtin");
    let report = match backend {
        "builtin" => {
            if req.task.is_some() {
                return Err("built-in specialists take structured input. Free text tasks require backend worker".into());
            }
            for key in ["dir", "path", "ifRevision", "includeModel", "repair"] {
                if fields.contains_key(key) {
                    return Err(format!("specialist input cannot set {key}").into());
                }
            }
            let scene = s.scene();
            let revision = s.revision;
            let result = thread::Builder::new()
                .name(format!("feta-{}", req.role))
                .stack_size(8 << 20)
                .spawn(move || {
                    let mut local = Session::default();
                    local.load(scene)?;
                    local.revision = revision;
                    operations::run(&mut local, op, input)
                })?
                .join()
                .map_err(|_| Fault::from("specialist stopped unexpectedly"))??;
            json!({"tool":op,"result":result})
        }
        "worker" => {
            let task = req.task.ok_or("worker backend requires task")?;
            text(&task, "task", 4096)?;
            worker(
                &json!({"version":1,"role":req.role,"access":"read-only",
                "task":task,"input":input,"inspection":s.inspect(None)?}),
                Duration::from_secs(60),
            )?
        }
        _ => return Err("specialist backend must be builtin or worker".into()),
    };
    Ok(json!({"role":req.role,"backend":backend,"report":report}))
}

const OUTPUT_LIMIT: u64 = 64 << 10;

fn worker(request: &Value, timeout: Duration) -> Result<Value, Fault> {
    let program = env::var_os("FETA_SPECIALIST_WORKER")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file())
        .ok_or(
            "worker backend requires a trusted absolute executable path in FETA_SPECIALIST_WORKER",
        )?;
    invoke(program, request, timeout)
}

fn invoke(program: PathBuf, request: &Value, timeout: Duration) -> Result<Value, Fault> {
    let work = tempfile::tempdir()?;
    // File-backed streams avoid a stalled worker blocking our stdin writes
    // or a descendant that inherits stdout preventing us from seeing EOF.
    let mut stdin = tempfile::tempfile()?;
    serde_json::to_writer(&mut stdin, request)?;
    stdin.write_all(b"\n")?;
    stdin.rewind()?;
    let mut stdout = tempfile::tempfile()?;
    let mut child = Command::new(program)
        .current_dir(work.path())
        .env("FETA_AGENT_CHILD", "1")
        .env_remove("FETA_SPECIALIST_WORKER")
        .stdin(stdin)
        .stdout(stdout.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        let state = child
            .try_wait()
            .and_then(|status| Ok((status, stdout.metadata()?.len())));
        match state {
            Ok((_, len)) if len > OUTPUT_LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("specialist output exceeds 64 KiB".into());
            }
            Ok((Some(status), _)) if status.success() => break,
            Ok((Some(_), _)) => return Err("specialist worker failed".into()),
            Ok((None, _)) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("specialist worker timed out or could not be monitored".into());
            }
        }
    }
    stdout.rewind()?;
    let mut bytes = Vec::new();
    stdout.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > OUTPUT_LIMIT {
        return Err("specialist output exceeds 64 KiB".into());
    }
    let reply = protocol::parse_unique(&bytes)?;
    let summary = reply["summary"]
        .as_str()
        .ok_or("specialist reply requires a summary")?;
    text(summary, "worker summary", 4096)?;
    Ok(reply)
}

#[cfg(all(test, unix))]
#[test]
fn stopped_worker_cannot_hold_the_server_open() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("stall");
    std::fs::write(&program, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let result = invoke(program, &json!({}), Duration::from_millis(30)).unwrap_err();
    assert!(result.message.contains("timed out"));
}
