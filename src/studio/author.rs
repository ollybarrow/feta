use super::{
    agent::Task, artifacts, focal::FrozenFocals, options::Options, prompts,
    registration::FrozenRegistration, save,
};
use feta::operations::Fault;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Base {
    pub issues: Vec<String>,
    pub model: PathBuf,
    pub views: Vec<PathBuf>,
    pub registration: Option<FrozenRegistration>,
    pub focals: Option<FrozenFocals>,
}

pub(super) fn run(opts: &Options, source: &Path, rounds: &Path) -> Result<Base, Fault> {
    let mut issues = Vec::new();
    for attempt in 1..=2 {
        let dir = rounds.join(format!("base-{attempt}"));
        fs::create_dir(&dir)?;
        Task {
            role: "author",
            instructions: prompts::AUTHOR,
            previous_model: None,
            issues: &issues,
            view_images: &[],
        }
        .execute(opts, source, &dir.join("agent.log"))?;
        let checked = capture(opts, source, &dir);
        match checked {
            Ok(result) => return Ok(result),
            Err(e) => {
                save(&dir.join("error.json"), &json!({"error":e.message}))?;
                issues = vec![e.message];
            }
        }
    }
    Err(format!(
        "author could not produce a renderable Feta project: {}",
        issues.join(", ")
    )
    .into())
}

pub(super) fn capture(opts: &Options, source: &Path, dir: &Path) -> Result<Base, Fault> {
    let base = artifacts::build(opts, source, dir)?;
    let registration = FrozenRegistration::capture(source, dir, &opts.references)?;
    let focals = FrozenFocals::capture(source, dir)?;
    let mut views = artifacts::render(
        opts,
        &base,
        source,
        dir,
        registration.as_ref(),
        focals.as_ref(),
    )?;
    let issues = super::survey::check(opts, &base, dir, &mut views)?;
    Ok(Base {
        issues,
        model: base,
        views,
        registration,
        focals,
    })
}

impl Base {
    pub(super) fn revise(
        &mut self,
        opts: &Options,
        source: &Path,
        dir: &Path,
        rejected: &[PathBuf],
    ) -> Result<(), Fault> {
        let candidate = artifacts::build(opts, source, dir)?;
        for earlier in rejected {
            if super::checkpoints::identical(&candidate, earlier)? {
                return Err("scene.json produced the same GLB as a rejected round; revise the editable geometry or materials and regenerate scene.json".into());
            }
        }
        artifacts::rebuild_notes(source)?;
        let mut images = artifacts::render(
            opts,
            &candidate,
            source,
            dir,
            self.registration.as_ref(),
            self.focals.as_ref(),
        )?;
        self.issues = super::survey::check(opts, &candidate, dir, &mut images)?;
        self.model = candidate;
        self.views = images;
        Ok(())
    }
}
