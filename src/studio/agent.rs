use super::{backend, options::Options, prompts};
use crate::agent::Provider;
use feta::operations::Fault;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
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
        let reviewer = self.role == "reviewer";
        let judge = self.role == "judge";
        let surveyor = self.role == "surveyor";
        let research = surveyor && opts.research;
        let modeler = !(reviewer || surveyor || judge);
        let images: Vec<_> = opts
            .references
            .iter()
            .chain(opts.style_reference.iter())
            .chain(self.view_images)
            .collect();
        let backend = backend::Backend {
            agent: &opts.agent,
            images: &images,
            modeler,
            research,
            cwd,
            log,
        };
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
        let mut prompt = Vec::new();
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
        if modeler && opts.agent.provider == Provider::Claude {
            writeln!(prompt,"For Claude Code, the following workspace limits override all shell and generator directions above. Use only the available file tools in the current directory. Write scene.json directly and include REBUILD.md with the exact Feta CLI commands for the user. Studio runs the build, measurements and rendering outside this turn. Use the embedded Feta scene schema below.")?;
            writeln!(prompt, "{}", feta::protocol::schema())?;
        }
        let (mut cmd, capture) = backend.prepare(
            &task,
            String::from_utf8(prompt).map_err(|_| "invalid prompt encoding")?,
        )?;
        cmd.stderr(Stdio::from(File::create(log)?));
        let start_ms = opts.started.elapsed().as_millis();
        let response = opts
            .control
            .execute(&mut cmd, self.revision, self.role, modeler)
            .and_then(|status| backend.result(status, capture));
        let end_ms = opts.started.elapsed().as_millis();
        super::save(
            &log.with_extension("timing.json"),
            &json!({
                "role":self.role,"revision":self.revision,"start_ms":start_ms,"end_ms":end_ms,"elapsed_ms":end_ms-start_ms,
                "agent":opts.agent.name(),"model":opts.agent.model,
                "success":response.is_ok(),
                "error":response.as_ref().err().map(|e| &e.code)
            }),
        )?;
        response
    }
}
