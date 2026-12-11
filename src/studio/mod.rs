mod agent;
mod artifacts;
mod author;
mod blender;
mod checkpoints;
mod focal;
mod options;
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
        self.status(json!({"status":"running","phase":"author"}))?;
        let author::Base {
            model: mut previous,
            mut views,
            mut issues,
            registration,
            focals,
        } = author::run(self.opts, &source, &rounds)?;
        let mut pending = issues.clone();
        let mut visual_issues = Vec::new();
        let mut rejected_models: Vec<std::path::PathBuf> = Vec::new();
        for number in 1..=REVIEW_ROUNDS {
            let dir = rounds.join(format!("{number:02}"));
            fs::create_dir(&dir)?;
            let (role, instructions) = if number == 1 {
                ("finisher", prompts::FINISHER)
            } else {
                ("repair", prompts::REPAIR)
            };
            self.status(json!({"status":"running","phase":role,"round":number}))?;
            let snapshot = checkpoints::stage(&source, &previous)?;
            Task {
                role,
                instructions,
                previous_model: Some(&snapshot),
                issues: &issues,
                view_images: &views,
            }
            .execute(self.opts, &source, &dir.join("agent.log"))?;
            let checked = (|| -> Result<_, Fault> {
                let candidate = artifacts::build(&source, &dir)?;
                for earlier in &rejected_models {
                    if checkpoints::identical(&candidate, earlier)? {
                        return Err("scene.json produced the same GLB as a rejected round; revise the editable geometry or materials and regenerate scene.json".into());
                    }
                }
                artifacts::rebuild_notes(&source)?;
                let mut images = artifacts::render(
                    self.opts,
                    &candidate,
                    &source,
                    &dir,
                    registration.as_ref(),
                    focals.as_ref(),
                )?;
                let failures = survey::check(self.opts, &candidate, &dir, &mut images)?;
                Ok((candidate, images, failures))
            })();
            match checked {
                Ok((candidate, images, failures)) => {
                    views = images;
                    previous = candidate;
                    if !failures.is_empty() {
                        rejected_models.push(previous.clone());
                        pending = visual_issues.clone();
                        pending.extend(failures);
                        issues = pending.clone();
                        continue;
                    }
                }
                Err(e) => {
                    issues = pending.clone();
                    issues.push(format!(
                        "The candidate could not be built and inspected: {}",
                        e.message
                    ));
                    save(&dir.join("error.json"), &json!({"issues":issues}))?;
                    continue;
                }
            }
            self.status(json!({"status":"running","phase":"review","round":number}))?;
            let review = review::inspect(self.opts, &dir, &views, &visual_issues)?;
            save(&dir.join("review.json"), &serde_json::to_value(&review)?)?;
            if review.accept {
                let model = self.root.join("model.glb");
                let preview = self.root.join("preview.png");
                fs::copy(dir.join("views/hero.png"), &preview)?;
                fs::copy(&previous, &model)?;
                let mut result = json!({"status":"accepted","round":number,"model":model,"preview":preview,
                    "views":dir.join("views"),"source":source,"project":self.root});
                if self.opts.measurements.is_some() {
                    result["audit"] = json!(dir.join("audit.json"));
                    result["measurements"] = json!(self.root.join("measurements.json"));
                }
                if !review.notes.is_empty() {
                    result["notes"] = json!(review.notes);
                }
                self.status(result.clone())?;
                return Ok(result);
            }
            rejected_models.push(previous.clone());
            visual_issues = review.issues;
            pending = visual_issues.clone();
            issues = pending.clone();
        }
        self.status(
            json!({"status":"unapproved","rounds":REVIEW_ROUNDS,"issues":issues,
            "latest_rendered_model":previous,"source":source}),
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
