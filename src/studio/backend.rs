//! Translate one Studio role to a local CLI. Only the final answer is persisted.
use crate::agent::{claude_result, Agent, Provider};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use feta::operations::Fault;
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
};

pub(super) struct Backend<'a> {
    pub agent: &'a Agent,
    pub cwd: &'a Path,
    pub log: &'a Path,
    pub images: &'a [&'a PathBuf],
    pub modeler: bool,
    pub research: bool,
}

impl Backend<'_> {
    fn access(&self) -> &'static str {
        if self.modeler {
            "workspace-write"
        } else {
            "read-only"
        }
    }

    fn codex(&self) -> Command {
        let mut cmd = self.agent.command();
        let cwd = self.cwd;
        let research = self.research;
        let modeler = self.modeler;
        let work_mode = self.access();
        cmd.current_dir(cwd)
            .args([
                "exec",
                "--skip-git-repo-check",
                "--ephemeral",
                "--ignore-user-config",
                "--disable",
                "apps",
                "--disable",
                "plugins",
                "--disable",
                "multi_agent",
                "-c",
                if research {
                    r#"web_search="live""#
                } else {
                    r#"web_search="disabled""#
                },
                "-c",
                "approval_policy=\"never\"",
                "--sandbox",
                work_mode,
                "-C",
            ])
            .arg(cwd);
        if !modeler {
            cmd.args(["--disable", "shell_tool"]);
        }
        if let Some(model) = &self.agent.model {
            cmd.arg("--model").arg(model);
        }
        cmd.arg("--output-last-message")
            .arg(self.log.with_extension("response"));
        for path in self.images {
            cmd.arg("--image").arg(path);
        }
        cmd.args(["--json", "-"]).env_remove("CODEX_THREAD_ID");
        cmd
    }

    pub fn prepare(&self, task: &Value, prompt: String) -> Result<(Command, Option<File>), Fault> {
        let mut input = tempfile::tempfile()?;
        let mut cmd = match self.agent.provider {
            Provider::Custom => {
                let request = json!({"version":1,"role":task["role"],"prompt":prompt,"task":task,
                    "images":self.images,"access":self.access(),"model":self.agent.model});
                serde_json::to_writer(&mut input, &request)?;
                writeln!(input)?;
                self.agent.command()
            }
            Provider::Codex | Provider::Claude => {
                let text = format!("{prompt}{task}\n");
                if self.agent.provider == Provider::Claude {
                    if self.images.is_empty() {
                        input.write_all(text.as_bytes())?;
                    } else {
                        claude_message(&mut input, self.images, &text)?;
                    }
                    self.agent
                        .claude(self.modeler, self.research, !self.images.is_empty())
                } else {
                    input.write_all(text.as_bytes())?;
                    self.codex()
                }
            }
        };
        input.rewind()?;
        cmd.current_dir(self.cwd).stdin(input);
        // Avoid blocking Studio's cancellation loop on a full stdout pipe.
        let capture = if self.agent.provider == Provider::Codex {
            cmd.stdout(Stdio::null());
            None
        } else {
            let f = tempfile::tempfile()?;
            cmd.stdout(f.try_clone()?);
            Some(f)
        };
        Ok((cmd, capture))
    }

    pub fn result(&self, status: ExitStatus, capture: Option<File>) -> Result<String, Fault> {
        let path = self.log.with_extension("response");
        let fail = || {
            format!(
                "{} agent failed with {status}, see {}",
                self.agent.name(),
                self.log.display()
            )
        };
        let Some(mut output) = capture else {
            if !status.success() {
                return Err(fail().into());
            }
            if fs::metadata(&path)?.len() > 1 << 20 {
                return Err("agent response exceeds 1 MiB".into());
            }
            return Ok(fs::read_to_string(path)?);
        };
        let claude = self.agent.provider == Provider::Claude;
        let max = if claude { 32 << 20 } else { 1 << 20 };
        output.rewind()?;
        let mut bytes = Vec::new();
        output.take(max + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max {
            return Err("agent output exceeds its capture limit".into());
        }
        let answer = if claude {
            claude_result(&bytes).map_err(|e| format!("{e}. See {}", self.log.display()))?
        } else {
            String::from_utf8(bytes).map_err(|_| "expected a UTF-8 agent response")?
        };
        if !status.success() {
            return Err(fail().into());
        }
        if answer.len() > 1 << 20 {
            return Err("agent response exceeds 1 MiB".into());
        }
        fs::write(path, &answer)?;
        Ok(answer)
    }
}

// Stream each base64 block to the input file. Avoid retaining the full set of
// reference and inspection images in memory during parallel reviews.
fn claude_message(out: &mut File, images: &[&PathBuf], text: &str) -> Result<(), Fault> {
    out.write_all(br#"{"type":"user","message":{"role":"user","content":["#)?;
    let mut total = 0;
    for path in images {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(5 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        total += bytes.len();
        if bytes.len() > 5 * 1024 * 1024 || total > 22 * 1024 * 1024 {
            return Err("Claude image input exceeds 5 MiB per file or 22 MiB combined. Reduce the reference images.".into());
        }
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if bytes.starts_with(&[255, 216, 255]) {
            "image/jpeg"
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            "image/gif"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return Err(format!(
                "Claude needs PNG, JPEG, GIF or WebP input at {}",
                path.display()
            )
            .into());
        };
        serde_json::to_writer(
            &mut *out,
            &json!({"type":"image","source":{"type":"base64","media_type":mime,"data":STANDARD.encode(bytes)}}),
        )?;
        out.write_all(b",")?;
    }
    serde_json::to_writer(&mut *out, &json!({"type":"text","text":text}))?;
    out.write_all(b"]}}\n")?;
    Ok(())
}
