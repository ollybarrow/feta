mod agent;
mod artifacts;
mod assembly;
mod author;
mod blender;
mod checkpoints;
mod design;
mod focal;
mod options;
mod parallel;
mod prompts;
mod registration;
mod review;
mod survey;

use agent::Task;
use feta::operations::Fault;
use options::Options;
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

const REVIEW_ROUNDS: usize = 4;

fn save(path: &Path, value: &Value) -> Result<(), Fault> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("missing parent")?)?;
    serde_json::to_writer_pretty(&mut temp, value)?;
    temp.write_all(b"\n")?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

struct Studio<'a> {
    root: &'a Path,
    opts: &'a Options,
}

impl Studio<'_> {
    fn status(&self, value: Value) -> Result<(), Fault> {
        save(&self.root.join("status.json"), &value)
    }

    fn produce(&self) -> Result<Value, Fault> {
        let source = self.root.join("source");
        let rounds = self.root.join("rounds");
        fs::create_dir(&source)?;
        fs::create_dir(source.join(".studio-inputs"))?;
        fs::create_dir(&rounds)?;
        if let Some(plan) = &self.opts.measurements {
            save(
                &source.join(".studio-inputs/measurements.json"),
                &serde_json::to_value(plan)?,
            )?;
        }
        let parallel = self.opts.team.is_some();
        let mut current = if let Some(team) = &self.opts.team {
            self.status(json!({"status":"running","phase":"components","jobs":team.jobs.len()}))?;
            parallel::assemble(self.opts, team, self.root, &source)?;
            let dir = rounds.join("01");
            fs::create_dir(&dir)?;
            artifacts::rebuild_notes(&source)?;
            author::capture(self.opts, &source, &dir)?
        } else {
            self.status(json!({"status":"running","phase":"author"}))?;
            author::run(self.opts, &source, &rounds)?
        };
        let mut pending = current.issues.clone();
        let mut visual_issues = Vec::new();
        let mut rejected_models = Vec::new();
        for number in 1..=REVIEW_ROUNDS {
            let dir = rounds.join(format!("{number:02}"));
            // In parallel mode the component artists finish their own work.
            // The first joined candidate goes through the same gates as every repair.
            if !parallel || number > 1 {
                fs::create_dir(&dir)?;
                let (role, instructions) = if number == 1 {
                    ("finisher", prompts::FINISHER)
                } else {
                    ("repair", prompts::REPAIR)
                };
                self.status(json!({"status":"running","phase":role,"round":number}))?;
                let snapshot = checkpoints::stage(&source, &current.model)?;
                Task {
                    role,
                    instructions,
                    previous_model: Some(&snapshot),
                    issues: &current.issues,
                    view_images: &current.views,
                }
                .execute(self.opts, &source, &dir.join("agent.log"))?;
                if let Err(e) = current.revise(self.opts, &source, &dir, &rejected_models) {
                    current.issues = pending.clone();
                    current.issues.push(format!(
                        "The candidate could not be built and inspected: {}",
                        e.message
                    ));
                    save(&dir.join("error.json"), &json!({"issues":current.issues}))?;
                    continue;
                }
            }
            if !current.issues.is_empty() {
                rejected_models.push(current.model.clone());
                pending = visual_issues.clone();
                pending.extend(current.issues);
                current.issues = pending.clone();
                continue;
            }
            self.status(json!({"status":"running","phase":"review","round":number}))?;
            let review = review::inspect(self.opts, &dir, &current.views, &visual_issues)?;
            save(&dir.join("review.json"), &serde_json::to_value(&review)?)?;
            if review.accept {
                let model = self.root.join("model.glb");
                let preview = self.root.join("preview.png");
                fs::copy(dir.join("views/hero.png"), &preview)?;
                fs::copy(&current.model, &model)?;
                let mut result = json!({"status":"accepted","round":number,"model":model,"preview":preview,
                    "views":dir.join("views"),"source":source,"project":self.root});
                if self.opts.measurements.is_some() {
                    result["audit"] = json!(dir.join("audit.json"));
                    result["measurements"] = json!(self.root.join("measurements.json"));
                }
                if !review.notes.is_empty() {
                    result["notes"] = json!(review.notes);
                }
                result["elapsed_ms"] = json!(self.opts.started.elapsed().as_millis());
                if let Some(count) = self.opts.parallel {
                    result["parallel"] = json!(count);
                }
                self.status(result.clone())?;
                return Ok(result);
            }
            rejected_models.push(current.model.clone());
            visual_issues = review.issues;
            pending = visual_issues.clone();
            current.issues = pending.clone();
        }
        self.status(
            json!({"status":"unapproved","rounds":REVIEW_ROUNDS,"issues":current.issues,
            "latest_rendered_model":current.model,"source":source}),
        )?;
        Err(format!(
            "model approval exhausted; project and review history: {}",
            self.root.display()
        )
        .into())
    }
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let mut opts = options::parse(args)?;
    let dest = std::env::current_dir()?.join(&opts.output);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(&dest)
        .map_err(|e| format!("could not reserve new project {}: {e}", dest.display()))?;
    let root = dest.canonicalize()?;
    let snapshot = opts
        .snapshot_inputs(&root)
        .and_then(|()| survey::prepare(&mut opts, &root));
    let studio = Studio {
        root: &root,
        opts: &opts,
    };
    let result = snapshot.and_then(|()| studio.produce());
    if let Err(e) = &result {
        // Only these two files denote an approved handoff. Preserve all round diagnostics.
        for name in ["model.glb", "preview.png"] {
            let _ = fs::remove_file(root.join(name));
        }
        let status = fs::read(root.join("status.json"))
            .ok()
            .and_then(|s| serde_json::from_slice::<Value>(&s).ok());
        if status.as_ref().is_none_or(|s| s["status"] != "unapproved") {
            let _ = studio.status(
                json!({"status":"failed","error":e.message,"project":root,"last_stage":status}),
            );
        }
    }
    result
}
