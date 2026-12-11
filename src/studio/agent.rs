use super::{options::Options, prompts};
use feta::operations::Fault;
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) struct Task<'a> {
    pub role: &'static str,
    pub instructions: &'static str,
    pub previous_model: Option<&'a Path>,
    pub issues: &'a [String],
    pub view_images: &'a [PathBuf],
}

impl Task<'_> {
    pub fn execute(&self, opts: &Options, cwd: &Path, log: &Path) -> Result<String, Fault> {
        let mut cmd = Command::new(&opts.codex);
        let reviewer = self.role == "reviewer";
        let work_mode = if reviewer {
            "read-only"
        } else {
            "workspace-write"
        };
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
                "web_search=\"disabled\"",
                "-c",
                "approval_policy=\"never\"",
                "--sandbox",
                work_mode,
                "-C",
            ])
            .arg(cwd);
        if reviewer {
            cmd.args(["--disable", "shell_tool"]);
        }
        let final_path = log.with_extension("response");
        cmd.arg("--output-last-message").arg(&final_path);
        for image in opts
            .references
            .iter()
            .chain(opts.style_reference.iter())
            .chain(self.view_images)
        {
            cmd.arg("--image").arg(image);
        }
        let task: Value = json!({"role":self.role,"brief":opts.brief,"feta":opts.feta,"canonical_scene":"scene.json",
            "references":opts.references,"style_reference":opts.style_reference,
            "attachment_counts":{"geometry_references":opts.references.len(),"style_references":usize::from(opts.style_reference.is_some()),"rendered_views":self.view_images.len()},
            "views":self.view_images,"previous_model":self.previous_model,"issues":self.issues});
        let mut prompt = tempfile::tempfile()?;
        if reviewer && opts.style_reference.is_some() {
            writeln!(prompt, "{}", prompts::STYLE_REVIEWER)?;
        } else {
            writeln!(prompt, "{}", self.instructions)?;
            if !reviewer {
                writeln!(prompt, "{}", prompts::NATIVE_TOOLS)?;
            }
            if opts.style_reference.is_some() {
                writeln!(prompt, "{}", prompts::STYLE_AUTHOR)?;
            }
        }
        writeln!(prompt, "{}", serde_json::to_string(&task)?)?;
        prompt.rewind()?;
        let status = cmd
            .args(["--json", "-"])
            .env_remove("CODEX_THREAD_ID")
            .stdin(prompt)
            .stdout(Stdio::null())
            .stderr(File::create(log)?)
            .status()
            .map_err(|e| format!("could not launch Codex {}: {e}", self.role))?;
        if !status.success() {
            return Err(format!(
                "Codex {} failed with {status}; see {}",
                self.role,
                log.display()
            )
            .into());
        }
        if fs::metadata(&final_path)?.len() > (1 << 20) {
            return Err("agent response exceeds 1 MiB".into());
        }
        Ok(fs::read_to_string(final_path)?)
    }
}
