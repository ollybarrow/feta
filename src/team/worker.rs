use crate::agent::{claude_result, Agent, Provider};
use feta::protocol::MAX_INPUT;
use serde_json::Value;
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    process::{Command, Stdio},
    sync::{mpsc, Mutex},
    thread,
};

const RESPONSE_INSTRUCTIONS: &str = "Complete the following Feta worker task. Return exactly the JSON requested in the task as your final message. Omit Markdown fences and surrounding commentary.\n\n";

fn read_bounded(stream: impl Read, description: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    stream
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("could not read {description}: {e}"))?;
    if bytes.len() > MAX_INPUT {
        return Err(format!("{description} exceeds 8 MiB"));
    }
    Ok(bytes)
}

fn task_input(request: &Value, builtin: bool) -> Result<File, String> {
    let json = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    if json.len() > MAX_INPUT {
        return Err("worker request exceeds 8 MiB".into());
    }
    // A seekable stdin lets workers write their results before reading the
    // task without filling two pipe buffers and deadlocking the parent.
    let mut input =
        tempfile::tempfile().map_err(|e| format!("could not create worker input: {e}"))?;
    let prepared = (|| -> io::Result<()> {
        if builtin {
            input.write_all(RESPONSE_INSTRUCTIONS.as_bytes())?;
        }
        input.write_all(&json)?;
        input.write_all(b"\n")?;
        input.rewind()
    })();
    prepared.map_err(|e| format!("could not prepare worker input: {e}"))?;
    Ok(input)
}

fn error_detail(stderr: &[u8]) -> String {
    let start = stderr.len().saturating_sub(4096);
    String::from_utf8_lossy(&stderr[start..]).trim().to_owned()
}

fn execute(mut command: Command, input: File, provider: Provider) -> Result<Vec<u8>, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(input)
        .stdout(if provider == Provider::Codex {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(Stdio::piped());
    // On macOS a concurrent spawn can inherit a peer's pipe before it is
    // marked close-on-exec, delaying EOF. Only serialize the spawn itself.
    static SPAWN: Mutex<()> = Mutex::new(());
    let mut child = {
        let _guard = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        command
            .spawn()
            .map_err(|e| format!("could not start worker {program}: {e}"))?
    };
    let stdout = child.stdout.take();
    let stderr = child
        .stderr
        .take()
        .expect("stderr was configured as a pipe");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut read_error = None;
    thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        if let Some(stdout) = stdout {
            let sender = sender.clone();
            scope.spawn(move || {
                let _ = sender.send((true, read_bounded(stdout, "worker stdout")));
            });
        }
        scope.spawn(move || {
            let _ = sender.send((false, read_bounded(stderr, "worker stderr")));
        });
        for (is_stdout, result) in receiver {
            match result {
                Ok(bytes) if is_stdout => out = bytes,
                Ok(bytes) => err = bytes,
                Err(message) if read_error.is_none() => {
                    let _ = child.kill();
                    read_error = Some(message);
                }
                Err(_) => {}
            }
        }
    });
    let status = child
        .wait()
        .map_err(|e| format!("could not wait for {program}: {e}"))?;
    if let Some(message) = read_error {
        return Err(message);
    }
    if !status.success() {
        let mut detail = error_detail(&err);
        if detail.is_empty() && provider == Provider::Claude && !out.is_empty() {
            if let Err(message) = claude_result(&out) {
                detail = error_detail(message.as_bytes());
            }
        }
        let suffix = if detail.is_empty() {
            String::new()
        } else {
            format!(": {detail}")
        };
        return Err(format!("worker {program} failed ({status}){suffix}"));
    }
    Ok(out)
}

pub(super) enum Worker<'a> {
    Builtin(Agent),
    External {
        program: &'a str,
        args: &'a [String],
    },
}

impl Worker<'_> {
    pub(super) fn call_raw(&self, request: &Value) -> Result<Vec<u8>, String> {
        let agent = match self {
            Worker::External { program, args } => {
                let mut command = Command::new(program);
                command.args(*args);
                return execute(command, task_input(request, false)?, Provider::Custom);
            }
            Worker::Builtin(agent) => agent,
        };
        let input = task_input(request, true)?;
        let dir = tempfile::Builder::new()
            .prefix("feta-team-")
            .tempdir()
            .map_err(|e| format!("could not create an isolated worker directory: {e}"))?;
        let root = dir
            .path()
            .canonicalize()
            .map_err(|e| format!("could not resolve the worker directory: {e}"))?;
        if agent.provider == Provider::Claude {
            let mut command = agent.claude(false, false, false);
            command.current_dir(&root);
            let envelope = execute(command, input, agent.provider)?;
            return claude_result(&envelope).map(String::into_bytes);
        }
        let response = root.join("last-message.json");
        let mut command = agent.command();
        command
            .current_dir(&root)
            .args([
                "exec",
                "--ephemeral",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "-C",
            ])
            .arg(&root)
            .arg("--output-last-message")
            .arg(&response);
        if let Some(model) = &agent.model {
            command.arg("--model").arg(model);
        }
        command.arg("-");
        execute(command, input, agent.provider)?;
        let file = File::open(response)
            .map_err(|e| format!("could not open the Codex final message: {e}"))?;
        read_bounded(file, "Codex final message")
    }
    pub(super) fn call(&self, request: &Value) -> Result<Value, String> {
        serde_json::from_slice(&self.call_raw(request)?)
            .map_err(|e| format!("worker returned invalid JSON: {e}"))
    }
}
