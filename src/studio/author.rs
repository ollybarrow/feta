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

pub(super) fn run(opts: &Options, source: &Path, rounds: &Path) -> Result<(Base, usize), Fault> {
    let mut issues = Vec::new();
    let mut failures = 0;
    for attempt in 1.. {
        if failures == 2 {
            break;
        }
        let revision = opts.control.revision()?;
        let dir = rounds.join(format!("base-{attempt}"));
        fs::create_dir(&dir)?;
        let result = Task {
            revision,
            role: "author",
            instructions: prompts::AUTHOR,
            previous_model: None,
            issues: &issues,
            view_images: &[],
        }
        .execute(opts, source, &dir.join("agent.log"));
        match result {
            Err(error) if error.code == "redirect" => continue,
            other => other?,
        };
        let sketch = opts.quality.mode.as_deref() == Some("sketch");
        let target = if sketch {
            rounds.join("01")
        } else {
            dir.clone()
        };
        let checked = (|| {
            if sketch {
                fs::create_dir(&target)?;
                artifacts::rebuild_notes(source)?;
            }
            capture(opts, source, &target)
        })();
        match checked {
            Ok(result) => return Ok((result, revision)),
            Err(e) if super::control::interrupted(&e) => return Err(e),
            Err(e) => {
                if sketch {
                    fs::rename(&target, dir.join("failed"))?;
                }
                failures += 1;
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
