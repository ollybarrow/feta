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
    pub revision: usize,
    pub role: &'static str,
    pub instructions: &'a str,
    pub previous_model: Option<&'a Path>,
    pub issues: &'a [String],
    pub view_images: &'a [PathBuf],
}

impl Task<'_> {
    pub fn execute(&self, opts: &Options, cwd: &Path, log: &Path) -> Result<String, Fault> {
        self.invoke(opts, cwd, log, None)
    }

    pub(super) fn invoke(
        &self,
        opts: &Options,
        cwd: &Path,
        log: &Path,
        job: Option<usize>,
    ) -> Result<String, Fault> {
        let mut cmd = Command::new(&opts.codex);
        let reviewer = self.role == "reviewer";
        let judge = self.role == "judge";
        let surveyor = self.role == "surveyor";
        let research = surveyor && opts.research;
        let modeler = !(reviewer || surveyor || judge);
        let work_mode = if !modeler {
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
        let mut task: Value = json!({"role":self.role,"measurements":opts.measurements,"research":research,"brief":opts.brief,"feta":opts.feta,"canonical_scene":"scene.json",
            "references":opts.references,"style_reference":opts.style_reference,
            "attachment_counts":{"geometry_references":opts.references.len(),"style_references":usize::from(opts.style_reference.is_some()),"rendered_views":self.view_images.len()},
            "views":self.view_images,"previous_model":self.previous_model,"issues":self.issues});
        if let Some(n) = opts.parallel {
            task["parallel"] = json!(n);
        }
        if let Some(team) = &opts.team {
            if modeler {
                task["team"] = json!(team);
            }
            if let Some(index) = job {
                task["job"] = json!(team.jobs[index]);
                task["budget"] = json!(team.budget(index));
                task["camera_owner"] = json!(index == 0);
            }
        }
        let mut prompt = tempfile::tempfile()?;
        if judge {
            writeln!(prompt, "{}", self.instructions)?;
        } else if surveyor {
            writeln!(prompt, "{}", self.instructions)?;
            if research {
                writeln!(prompt, "{}", super::survey::RESEARCH)?;
            }
        } else if reviewer && opts.style_reference.is_some() {
            writeln!(prompt, "{}", prompts::STYLE_REVIEWER)?;
        } else {
            writeln!(prompt, "{}", self.instructions)?;
            if modeler {
                writeln!(prompt, "{}", opts.quality.directives)?;
                writeln!(prompt, "{}", prompts::NATIVE_TOOLS)?;
                if opts.blender.is_some() {
                    writeln!(prompt, "For this external renderer, use `feta build scene.json --standard -o check.glb` for scratch builds and include --standard in REBUILD.md so it recreates the delivered file.")?;
                }
            }
            if opts.style_reference.is_some() {
                writeln!(prompt, "{}", prompts::STYLE_AUTHOR)?;
            }
        }
        if opts.parallel.is_some() && self.role == "repair" {
            writeln!(prompt, "{}", prompts::JOIN_REPAIR)?;
        }
        if opts.measurements.is_some() && job.is_none() && !judge {
            let guidance = if reviewer {
                super::survey::REVIEW
            } else {
                super::survey::BUILD
            };
            writeln!(prompt, "{guidance}")?;
        }
        let changes = opts.control.instructions(self.revision)?;
        if !changes.is_empty() {
            task["redirects"] = json!(changes);
            writeln!(prompt, "task.redirects are user design changes, in chronological order. The latest direction supersedes earlier aesthetic requirements. Keep unaffected work, inspect any partial edits, and honor the frozen measurements if present. Judge the revised brief, including every applicable change. Report incompatible requests instead of changing checks or bypassing validation.")?;
        }
        writeln!(prompt, "{}", serde_json::to_string(&task)?)?;
        prompt.rewind()?;
        let start_ms = opts.started.elapsed().as_millis();
        cmd.args(["--json", "-"])
            .env_remove("CODEX_THREAD_ID")
            .stdin(prompt)
            .stdout(Stdio::null())
            .stderr(File::create(log)?);
        let status = opts
            .control
            .execute(&mut cmd, self.revision, self.role, modeler);
        let end_ms = opts.started.elapsed().as_millis();
        super::save(
            &log.with_extension("timing.json"),
            &json!({
                "role":self.role,"revision":self.revision,"start_ms":start_ms,"end_ms":end_ms,"elapsed_ms":end_ms-start_ms,
                "success":status.as_ref().is_ok_and(|s| s.success()),
                "error":status.as_ref().err().map(|e| &e.code)
            }),
        )?;
        let status = status?;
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
