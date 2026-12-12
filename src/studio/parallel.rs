//! One isolated workspace per modeler. Component results never publish an export.
use super::{
    agent::Task,
    assembly::{self, Component},
    design::Team,
    options::Options,
    prompts, save,
};
use feta::operations::Fault;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
};

const ATTEMPTS: usize = 3;
struct Work {
    index: usize,
    cwd: PathBuf,
    logs: PathBuf,
    attempts: usize,
    revision: usize,
    redirects: usize,
    issues: Vec<String>,
    ready: Option<Component>,
}

impl Work {
    fn new(index: usize, id: &str, workspace: &Path, records: &Path) -> Result<Self, Fault> {
        let cwd = workspace.join(id);
        let logs = records.join(id);
        fs::create_dir(&cwd)?;
        fs::create_dir(&logs)?;
        Ok(Self {
            index,
            cwd,
            logs,
            attempts: 0,
            revision: 0,
            redirects: 0,
            issues: vec![],
            ready: None,
        })
    }

    fn event(&self, status: &str) -> Result<(), Fault> {
        save(
            &self.logs.join("status.json"),
            &json!({
                "status":status, "attempts":self.attempts, "issues":self.issues, "revision":self.revision
            }),
        )
    }

    fn build(&mut self, opts: &Options) -> Result<(), Fault> {
        while self.attempts < ATTEMPTS + self.redirects {
            self.revision = opts.control.revision()?;
            self.attempts += 1;
            self.event("running")?;
            let dir = self.logs.join(format!("{:02}", self.attempts));
            fs::create_dir(&dir)?;
            let task = Task {
                role: "component",
                revision: self.revision,
                instructions: prompts::COMPONENT,
                previous_model: None,
                issues: &self.issues,
                view_images: &[],
            };
            let output = task
                .invoke(opts, &self.cwd, &dir.join("agent.log"), Some(self.index))
                .and_then(|_| Component::load(opts, &self.cwd, &dir, self.index));
            match output {
                Ok(component) => {
                    fs::copy(self.cwd.join("scene.json"), dir.join("scene.json"))?;
                    self.ready = Some(component);
                    self.issues.clear();
                    return self.event("accepted");
                }
                Err(error) if error.code == "redirect" => {
                    self.redirects += 1;
                    self.issues
                        .push("Update this component for the latest design change.".into());
                }
                Err(error) if super::control::interrupted(&error) => {
                    self.issues = vec![error.message.clone()];
                    self.event(&error.code)?;
                    return Err(error);
                }
                Err(error) => {
                    self.issues = vec![error.message];
                    save(&dir.join("error.json"), &json!({"issues":self.issues}))?;
                }
            }
        }
        self.event("failed")?;
        Err(self.issues.join(" ").into())
    }
}

fn dispatch(opts: &Options, team: &Team, jobs: &mut [Work]) -> Result<(), Fault> {
    thread::scope(|scope| {
        let mut pending = vec![];
        for work in jobs.iter_mut().filter(|w| w.ready.is_none()) {
            let id = &team.jobs[work.index].id;
            pending.push((id, scope.spawn(move || work.build(opts))));
        }
        // Always collect every result, even when the first worker exhausted its attempts.
        let errors: Vec<_> = pending
            .into_iter()
            .filter_map(|(id, handle)| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("modeler thread panicked".into()))
                    .err()
                    .map(|e| (id, e))
            })
            .collect();
        if let Some((_, e)) = errors.iter().find(|(_, e)| super::control::interrupted(e)) {
            return Err(super::control::fault(&e.code, &e.message));
        }
        if !errors.is_empty() {
            let errors: Vec<_> = errors
                .into_iter()
                .map(|(id, e)| format!("{id}: {}", e.message))
                .collect();
            return Err(format!(
                "parallel components failed after local retries: {}",
                errors.join(", ")
            )
            .into());
        }
        Ok(())
    })
}

pub(super) fn assemble(
    opts: &Options,
    team: &Team,
    root: &Path,
    source: &Path,
) -> Result<usize, Fault> {
    let workspace = source.join("components");
    let records = root.join("components");
    fs::create_dir(&workspace)?;
    fs::create_dir(&records)?;
    fs::copy(root.join("team.json"), source.join("team.json"))?;
    let mut jobs: Vec<Work> = team
        .jobs
        .iter()
        .enumerate()
        .map(|(i, j)| Work::new(i, &j.id, &workspace, &records))
        .collect::<Result<_, _>>()?;
    loop {
        dispatch(opts, team, &mut jobs)?;
        let ready: Vec<_> = jobs
            .iter()
            .map(|w| w.ready.as_ref().expect("successful component"))
            .collect();
        let conflicts = assembly::conflicts(team, &ready)?;
        if conflicts.iter().all(Vec::is_empty) {
            break;
        }
        for (w, issues) in jobs.iter_mut().zip(conflicts) {
            if !issues.is_empty() {
                w.ready = None;
                w.issues = issues;
                save(
                    &w.logs.join(format!("{:02}/conflict.json", w.attempts)),
                    &json!({"issues":w.issues}),
                )?;
                w.event("retry")?;
            }
        }
    }
    // Already-finished components may predate a redirect. The joined
    // model then requires a whole-project repair before it can be reviewed.
    let revision = jobs.iter().map(|w| w.revision).min().ok_or("empty team")?;
    let parts = jobs
        .into_iter()
        .map(|w| w.ready.expect("checked component"))
        .collect();
    assembly::join(team, parts, source)?;
    Ok(revision)
}
