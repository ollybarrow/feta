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
        let draft = source.join("model.glb");
        if draft.try_exists()? {
            fs::remove_file(&draft)?;
        }
        Task {
            role: "author",
            instructions: prompts::AUTHOR,
            previous_model: None,
            issues: &issues,
            view_images: &[],
        }
        .execute(opts, source, &dir.join("agent.log"))?;
        let checked = (|| -> Result<_, Fault> {
            let native = dir.join("native.glb");
            artifacts::native(source, &native)?;
            let base = dir.join("model.glb");
            if draft.try_exists()? {
                artifacts::validate_model(&draft)?;
                fs::rename(&draft, &base)?;
            } else {
                fs::copy(native, &base)?;
            }
            let registration = FrozenRegistration::capture(source, &dir, &opts.references)?;
            let focals = FrozenFocals::capture(source, &dir)?;
            let views = artifacts::render(
                opts,
                &base,
                source,
                &dir,
                registration.as_ref(),
                focals.as_ref(),
            )?;
            Ok(Base {
                model: base,
                views,
                registration,
                focals,
            })
        })();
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
