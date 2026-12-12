use super::{annotate, judge, save, Candidate, Options};
use feta::operations::Fault;
use serde_json::{json, Value};
use std::{path::Path, thread};

#[derive(Default)]
pub(super) struct History {
    candidates: Vec<Candidate>,
    comparisons: Vec<Value>,
    winner: Option<usize>,
    guidance: String,
    wave: usize,
    stop: Option<&'static str>,
}

impl History {
    pub fn status(&self, opts: &Options, root: &Path, state: &str) -> Value {
        let mut status = json!({
            "project":root, "status":state, "wave":self.wave,
            "winner":self.winner.map(|i| &self.candidates[i].id),
            "candidates":self.candidates, "comparisons":self.comparisons,
            "elapsed_ms":opts.started.elapsed().as_millis(), "stop_reason":self.stop
        });
        annotate(opts, &mut status);
        status
    }

    fn compete(&mut self, opts: &Options, root: &Path) -> Result<bool, Fault> {
        let width = opts.quality.lanes.unwrap();
        let start = self.candidates.len();
        let mut available = opts.control.remaining();
        // Reserve enough for a complete minimal build and comparison. Repairs and
        // retries still charge the same atomic counter shared by every worker.
        for slot in 0..width.max(2) {
            let parent = self
                .winner
                .filter(|_| slot == 0)
                .map(|i| &self.candidates[i]);
            let build = if parent.is_some() {
                2
            } else {
                opts.parallel.unwrap_or(2) + 1
            };
            let cost = build + usize::from(self.winner.is_some() || slot > 0);
            if available < cost || opts.control.exhausted() {
                break;
            }
            available -= cost;
            self.candidates
                .push(Candidate::new(root, start + slot, self.wave, parent));
        }
        if self.candidates.len() == start {
            return Ok(false);
        }
        save(
            &root.join("status.json"),
            &self.status(opts, root, "running"),
        )?;
        let guidance = &self.guidance;
        for group in self.candidates[start..].chunks_mut(width) {
            thread::scope(|scope| {
                for candidate in group {
                    scope.spawn(move || candidate.compete(opts, guidance));
                }
            });
        }
        Ok(true)
    }

    fn evaluate(&mut self, opts: &Options, root: &Path, revision: usize) -> Result<usize, Fault> {
        let mut valid = 0;
        for index in 0..self.candidates.len() {
            let b = &self.candidates[index];
            if b.wave != self.wave || !b.accepted(revision) {
                continue;
            }
            let Some(best) = self.winner else {
                self.winner = Some(index);
                continue;
            };
            if opts.control.exhausted() {
                break;
            }
            let a = &self.candidates[best];
            let dir = root.join("comparisons").join(format!("{}-{}", a.id, b.id));
            let mut record = json!({"a":a.id,"b":b.id,"dir":dir,"revision":revision});
            let decision = judge::compare(opts, &dir, a, b, revision);
            match decision {
                Ok(None) => {
                    valid += 1;
                    record["identical_exports"] = json!(true);
                }
                Ok(Some(verdict)) => {
                    valid += 1;
                    if matches!(verdict.winner, judge::Choice::B) {
                        self.winner = Some(index);
                    }
                    self.guidance = serde_json::to_string(&verdict.refinements)?;
                    record["decision"] = json!(verdict);
                }
                Err(e) if matches!(e.code.as_str(), "redirect" | "cancelled") => return Err(e),
                Err(e) => record["error"] = json!(e.message),
            }
            record["selected"] = json!(self.candidates[self.winner.unwrap()].id);
            save(&dir.join("decision.json"), &record)?;
            self.comparisons.push(record);
            save(
                &root.join("status.json"),
                &self.status(opts, root, "running"),
            )?;
        }
        Ok(valid)
    }

    fn finish(&self, opts: &Options, root: &Path, revision: usize) -> Result<Value, Fault> {
        let Some(index) = self.winner else {
            let code = if self.stop == Some("budget") {
                "budget"
            } else {
                "unapproved"
            };
            return Err(Fault {
                code: code.into(),
                ..format!(
                    "no current design passed Studio review ({code}); see {}",
                    root.display()
                )
                .into()
            });
        };
        opts.control.publish(revision, || {
            let mut status = self.status(opts, root, "accepted");
            self.candidates[index].deliver(root, &mut status)?;
            save(&root.join("status.json"), &status)?;
            Ok(status)
        })
    }

    pub fn run(&mut self, opts: &Options, root: &Path) -> Result<Value, Fault> {
        let repeat = opts.quality.mode.as_deref() == Some("masterpiece");
        let mut stagnant = 0;
        loop {
            self.wave += 1;
            self.stop = None;
            let started = opts.control.revision()?;
            let previous = self.winner;
            let ran = self.compete(opts, root)?;
            let revision = opts.control.revision()?;
            if self
                .winner
                .is_some_and(|i| !self.candidates[i].accepted(revision))
            {
                self.winner = None;
                self.guidance.clear();
            }
            let compared = match self.evaluate(opts, root, revision) {
                Err(e) if e.code == "redirect" => {
                    self.winner = None;
                    self.guidance.clear();
                    continue;
                }
                result => result?,
            };
            stagnant = if previous == self.winner {
                stagnant + 1
            } else {
                0
            };
            if !ran {
                self.wave -= 1;
            }
            self.stop = if opts.control.exhausted() || !ran {
                Some("budget")
            } else if self.winner.is_none() && revision != started {
                stagnant = 0;
                continue;
            } else if repeat && stagnant < 2 {
                continue;
            } else if self.winner.is_none() {
                Some("unapproved")
            } else if !repeat {
                Some("completed")
            } else if compared == 0 {
                Some("no_comparison")
            } else {
                Some("plateau")
            };
            match self.finish(opts, root, revision) {
                Err(e) if e.code == "redirect" => {
                    self.winner = None;
                    self.guidance.clear();
                }
                result => return result,
            }
        }
    }
}
