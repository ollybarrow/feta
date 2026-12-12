use super::{agent::Task, options::Options, prompts};
use feta::operations::Fault;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Verdict {
    pub accept: bool,
    pub issues: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

fn verdict(text: &str) -> Result<Verdict, Fault> {
    let v: Verdict = serde_json::from_str(text)?;
    if v.issues.iter().any(|s| s.trim().is_empty()) || v.accept != v.issues.is_empty() {
        return Err(
            "review must either accept with no issues or reject with specific corrections".into(),
        );
    }
    if v.notes.iter().any(|s| s.trim().is_empty()) {
        return Err("review notes must contain nonempty observations".into());
    }
    Ok(v)
}

pub(super) fn inspect(
    opts: &Options,
    dir: &Path,
    views: &[PathBuf],
    previous_issues: &[String],
    revision: usize,
) -> Result<Verdict, Fault> {
    let mut issues = previous_issues.to_vec();
    for attempt in 1..=2 {
        let seat = tempfile::Builder::new().prefix("feta-review-").tempdir()?;
        let name = if attempt == 1 {
            "reviewer.log"
        } else {
            "reviewer-retry.log"
        };
        let response = Task {
            role: "reviewer",
            revision,
            instructions: prompts::REVIEWER,
            previous_model: None,
            issues: &issues,
            view_images: views,
        }
        .execute(opts, seat.path(), &dir.join(name));
        match response.and_then(|text| verdict(&text)) {
            Ok(verdict) => return Ok(verdict),
            Err(error) if super::control::interrupted(&error) => return Err(error),
            Err(error) if attempt == 1 => {
                issues.push(format!("No valid verdict was recorded: {}. Review these same images and return a single object with boolean accept and array issues.", error.message));
            }
            Err(error) => {
                return Err(format!(
                    "could not obtain a valid reviewer decision: {}",
                    error.message
                )
                .into())
            }
        }
    }
    unreachable!()
}
