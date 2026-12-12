use super::{author::Base, checkpoints, prompts, quality, review, save, Studio, Task};
use feta::operations::Fault;
use serde_json::{json, Value};
use std::{fs, path::Path};

impl Studio<'_> {
    pub(super) fn rounds(
        &self,
        source: &Path,
        mut current: Base,
        initial: usize,
    ) -> Result<Value, Fault> {
        let mut pending = current.issues.clone();
        let mut visual = Vec::new();
        let mut rejected = Vec::new();
        let mut completed = 0;
        let opts = self.opts;
        let first_ready = opts.team.is_some() || opts.quality.mode.as_deref() == Some("sketch");

        for number in 1.. {
            let dir = self.root.join(format!("rounds/{number:02}"));
            let edit = number != 1 || !first_ready;
            let revision = if edit {
                opts.control.revision()?
            } else {
                initial
            };
            if edit {
                fs::create_dir(&dir)?;
            }
            let attempt = (|| {
                opts.control.check(revision)?;
                if edit {
                    let (role, instructions) = if number == 1 {
                        ("finisher", prompts::FINISHER)
                    } else {
                        ("repair", prompts::REPAIR)
                    };
                    self.status(
                        json!({"status":"running","phase":role,"round":number,"revision":revision}),
                    )?;
                    let snapshot = checkpoints::stage(source, &current.model)?;
                    Task {
                        revision,
                        role,
                        instructions,
                        previous_model: Some(&snapshot),
                        issues: &current.issues,
                        view_images: &current.views,
                    }
                    .execute(opts, source, &dir.join("agent.log"))?;
                    if let Err(e) = current.revise(opts, source, &dir, &rejected) {
                        if super::control::interrupted(&e) {
                            return Err(e);
                        }
                        current.issues = pending.clone();
                        current.issues.push(format!(
                            "The candidate could not be built and inspected: {}",
                            e.message
                        ));
                        save(&dir.join("error.json"), &json!({"issues":current.issues}))?;
                        return Ok(None);
                    }
                }
                if !current.issues.is_empty() {
                    rejected.push(current.model.clone());
                    pending = visual.clone();
                    pending.append(&mut current.issues);
                    current.issues = pending.clone();
                    return Ok(None);
                }
                self.status(
                    json!({"status":"running","phase":"review","round":number,"revision":revision}),
                )?;
                let review = review::inspect(opts, &dir, &current.views, &visual, revision)?;
                save(&dir.join("review.json"), &serde_json::to_value(&review)?)?;
                if review.accept {
                    return self
                        .finish(revision, || self.accept(number, revision, &review.notes))
                        .map(Some);
                }
                rejected.push(current.model.clone());
                visual = review.issues;
                pending = visual.clone();
                current.issues = pending.clone();
                Ok(None)
            })();
            let attempt = attempt.and_then(|result| {
                if result.is_none() {
                    opts.control.check(revision)?;
                    if completed + 1 == opts.rounds {
                        self.finish(revision, || {
                            self.status(json!({"status":"unapproved","rounds":number,
                            "issues":current.issues,"revision":revision,
                            "latest_rendered_model":current.model,"source":source}))
                        })?;
                        return Err(format!(
                            "model approval exhausted; project and review history: {}",
                            self.root.display()
                        )
                        .into());
                    }
                }
                Ok(result)
            });
            match attempt {
                Ok(Some(result)) => return Ok(result),
                Ok(None) => completed += 1,
                Err(error) if error.code == "redirect" => {
                    // Keep the old renders and editable work. The next round must
                    // rebuild, re-audit and obtain its own independent verdict.
                    save(&dir.join("superseded.json"), &json!({"revision":revision}))?;
                    current.issues = pending.clone();
                    current.issues.push(
                        "Apply the user’s revised design direction to the existing scene.".into(),
                    );
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!()
    }

    fn finish<T>(
        &self,
        revision: usize,
        publish: impl FnOnce() -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let control = &self.opts.control;
        if control.is_root(self.root) {
            control.publish(revision, publish)
        } else {
            // Individual candidates are eligible only for this revision.
            // The competition owns the final handoff and closes the queue.
            control.check(revision)?;
            publish()
        }
    }

    fn accept(&self, number: usize, revision: usize, notes: &[String]) -> Result<Value, Fault> {
        let dir = self.root.join(format!("rounds/{number:02}"));
        let model = self.root.join("model.glb");
        let preview = self.root.join("preview.png");
        fs::copy(dir.join("views/hero.png"), &preview)?;
        fs::copy(dir.join("model.glb"), &model)?;
        let mut result = json!({"status":"accepted","round":number,"revision":revision,
            "model":model,"preview":preview,"views":dir.join("views"),
            "source":self.root.join("source"),"project":self.root});
        if self.opts.measurements.is_some() {
            result["audit"] = json!(dir.join("audit.json"));
            result["measurements"] = json!(self.root.join("measurements.json"));
        }
        if !notes.is_empty() {
            result["notes"] = json!(notes);
        }
        result["elapsed_ms"] = json!(self.opts.started.elapsed().as_millis());
        if let Some(count) = self.opts.parallel {
            result["parallel"] = json!(count);
        }
        quality::annotate(self.opts, &mut result);
        self.status(result.clone())?;
        Ok(result)
    }
}
