//! Shared local agent selection for Studio and Team.
mod claude;
pub use claude::claude_result;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Codex,
    Claude,
    Custom,
}

#[derive(Clone)]
pub struct Agent {
    pub provider: Provider,
    pub executable: PathBuf,
    pub model: Option<String>,
}

pub(crate) fn executable(name: &Path) -> Result<PathBuf, String> {
    if name.components().count() > 1 || name.is_absolute() {
        return fs::canonicalize(name)
            .map_err(|e| format!("cannot locate {}: {e}", name.display()));
    }
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return candidate.canonicalize().map_err(|e| e.to_string());
        }
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat"] {
            let file = candidate.with_extension(ext);
            if file.is_file() {
                return file.canonicalize().map_err(|e| e.to_string());
            }
        }
    }
    Err(format!("could not find {} on PATH", name.display()))
}

impl Agent {
    pub fn resolve(
        name: Option<&str>,
        model: Option<&str>,
        command: Option<&str>,
    ) -> Result<Self, String> {
        if model.is_some_and(|m| {
            m.is_empty() || m.trim() != m || m.starts_with('-') || m.chars().any(char::is_control)
        }) {
            return Err("expected a nonempty model name after --model".into());
        }
        let (provider, program) = if let Some(path) = command {
            if name.is_some() || path.trim().is_empty() {
                return Err("use either --agent or --agent-command PATH".into());
            }
            (Provider::Custom, PathBuf::from(path))
        } else {
            let default = env::var("FETA_AGENT").unwrap_or_else(|_| "codex".into());
            let (provider, key, bin) = match name.unwrap_or(&default) {
                "codex" => (Provider::Codex, "FETA_CODEX", "codex"),
                "claude" | "claude-code" => (Provider::Claude, "FETA_CLAUDE", "claude"),
                other => return Err(format!("unknown agent {other:?}. Choose codex or claude.")),
            };
            (
                provider,
                PathBuf::from(env::var_os(key).unwrap_or_else(|| bin.into())),
            )
        };
        let executable = executable(&program)?;
        if !executable.is_file() {
            return Err(format!(
                "expected an agent executable: {}",
                executable.display()
            ));
        }
        Ok(Self {
            provider,
            executable,
            model: model.map(str::to_owned),
        })
    }
    pub fn name(&self) -> &'static str {
        match self.provider {
            Provider::Codex => "codex",
            Provider::Claude => "claude",
            Provider::Custom => "custom",
        }
    }
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(&self.executable);
        cmd.env("FETA_AGENT_CHILD", "1");
        cmd
    }

    pub fn claude(&self, modeler: bool, research: bool, multimodal: bool) -> Command {
        let mut cmd = self.command();
        // Restricted mode confines file tools to the working directory. No
        // child needs a shell, local plugins, or the caller's MCP servers.
        let tools = if modeler {
            "Read,Write,Edit,Glob,Grep"
        } else if research {
            "WebSearch"
        } else {
            ""
        };
        cmd.args([
            "-p",
            "--restricted",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--permission-mode",
            "dontAsk",
            "--tools",
            tools,
        ]);
        if !tools.is_empty() {
            cmd.args(["--allowedTools", tools]);
        }
        if multimodal {
            cmd.args([
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
            ]);
        } else {
            cmd.args(["--output-format", "json"]);
        }
        if let Some(model) = &self.model {
            cmd.arg("--model").arg(model);
        }
        cmd
    }
}
