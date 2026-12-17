//! Retain raw evidence with opt-in local storage. Replay recomputes dimensional
//! changes from the readings and cannot execute notes or trust stored edits.
mod measure;
mod replay;
mod schema;

use super::{intelligence, tool, Fault};
use crate::{model::valid_name, session::Session};
use measure::{evaluate, limit, Measurement, Report};
pub(super) use schema::descriptors;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const TAG: &str = "prototype-feedback-v1";
const MAX_CONTEXT: usize = 40;
const MAX_NOTES: usize = 2048;

#[derive(Deserialize, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Accepted,
    Rejected,
}

impl Outcome {
    fn tag(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
        }
    }
}

// Store only data needed to recompute the result. CAD, scenes, output paths
// and suggested changes never enter a record.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Feedback {
    version: u8,
    context: String,
    outcome: Outcome,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    measurements: Vec<Measurement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    max_correction_mm: f64,
}

fn profile(name: &str) -> Result<String, Fault> {
    if !name.is_ascii() || name.len() > MAX_CONTEXT || !valid_name(name) {
        return Err(format!("context must contain 1 to {MAX_CONTEXT} printable ASCII characters without outer spaces").into());
    }
    Ok(format!("profile:{name}"))
}

fn validate_rows(value: &Value) -> Result<(), Fault> {
    let array = value
        .as_array()
        .filter(|a| (1..=measure::MAX_ROWS).contains(&a.len()))
        .ok_or("supply 1 to 64 measurement objects")?;
    for row in array {
        if !row.is_object()
            || row.get("nominalMm").is_some_and(Value::is_null)
            || row.get("calibration").is_some_and(|v| !v.is_object())
        {
            return Err("each measurement must be an object with explicit dimensions".into());
        }
    }
    Ok(())
}

fn rows(value: Value) -> Result<Vec<Measurement>, Fault> {
    validate_rows(&value)?;
    Ok(serde_json::from_value(value)?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Trial {
    context: String,
    outcome: Option<Outcome>,
    notes: Option<String>,
    measurements: Option<Value>,
    max_correction_mm: Option<f64>,
    #[serde(default)]
    persist: bool,
}

fn validate_outcome(
    outcome: Outcome,
    notes: Option<&str>,
    report: Option<&Report>,
) -> Result<(), Fault> {
    if let Some(notes) = notes {
        if notes.trim().is_empty() || notes.chars().count() > MAX_NOTES {
            return Err(
                format!("notes must contain text of at most {MAX_NOTES} characters").into(),
            );
        }
    }
    match (outcome, report) {
        (Outcome::Accepted, Some(r)) if !r.pass => {
            Err("cannot accept a failed or inconclusive dimensional check".into())
        }
        (Outcome::Rejected, Some(r)) if r.pass && notes.is_none() => {
            Err("supply notes explaining rejection when dimensions pass".into())
        }
        (_, None) if notes.is_none() => {
            Err("provide notes when recording an outcome without measurements".into())
        }
        _ => Ok(()),
    }
}

fn learn(s: &Session, args: Value) -> Result<Value, Fault> {
    let trial: Trial = serde_json::from_value(args)?;
    let context_tag = profile(&trial.context)?;
    let max_correction_mm = limit(trial.max_correction_mm)?;
    let measurements = trial
        .measurements
        .map(rows)
        .transpose()?
        .unwrap_or_default();
    let report = (!measurements.is_empty())
        .then(|| evaluate(&measurements, max_correction_mm))
        .transpose()?;
    let outcome = match (trial.outcome, &report) {
        (Some(outcome), _) => outcome,
        (None, Some(report)) => {
            if report.pass {
                Outcome::Accepted
            } else {
                Outcome::Rejected
            }
        }
        (None, None) => return Err("give an outcome when no dimensions were measured".into()),
    };
    validate_outcome(outcome, trial.notes.as_deref(), report.as_ref())?;
    let feedback = Feedback {
        version: 1,
        context: trial.context,
        outcome,
        measurements,
        notes: trial.notes,
        max_correction_mm,
    };
    let mut result = json!({"feedback":feedback,"persisted":trial.persist});
    if let Some(report) = report {
        result["report"] = json!(report);
    }
    if trial.persist {
        let names = feedback
            .measurements
            .iter()
            .map(|m| m.parameter.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let summary = format!(
            "{} trial. {}. {}",
            outcome.tag(),
            if names.is_empty() {
                "No dimensions recorded".into()
            } else {
                format!("Measured {names}")
            },
            feedback.notes.as_deref().unwrap_or_default()
        );
        let saved = intelligence::run(
            s,
            "remember_solution",
            json!({
                "title":feedback.context,"tags":[TAG,context_tag,outcome.tag()],
                "solution":summary.chars().take(4096).collect::<String>(),
                "payload":{"type":TAG,"feedback":feedback}
            }),
        )?;
        result["id"] = saved["id"].clone();
    }
    Ok(result)
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    match op {
        "validate_physical_prototype" => Ok(json!(evaluate(
            &rows(args["measurements"].take())?,
            limit(args["maxCorrectionMm"].as_f64())?
        )?)),
        "learn_from_feedback" => learn(s, args),
        "retrieve_feedback" => replay::retrieve(s, args),
        "apply_feedback" => replay::apply(s, args),
        _ => Err("unknown feedback tool".into()),
    }
}
