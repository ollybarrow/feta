//! Retain raw evidence with opt-in local storage. Replay recomputes dimensional
//! changes from the readings and cannot execute notes or trust stored edits.
mod measure;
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

fn read(s: &Session, id: &str) -> Result<Value, Fault> {
    let record = intelligence::run(s, "retrieve_designs", json!({"id":id}))?;
    if record["payload"]["type"] != TAG {
        return Err("record does not contain prototype feedback".into());
    }
    Ok(record)
}

fn parse_record(data: Value) -> Result<Feedback, Fault> {
    let fields = data.as_object().ok_or("expected a feedback object")?;
    if fields.get("outcome").is_some_and(|v| !v.is_string()) {
        return Err("feedback outcome must be a string".into());
    }
    if fields.get("notes").is_some_and(Value::is_null) {
        return Err("feedback notes cannot be null".into());
    }
    if let Some(value) = fields.get("measurements") {
        validate_rows(value)?;
    }
    let record: Feedback = serde_json::from_value(data)?;
    if record.version != 1 {
        return Err("unsupported feedback version".into());
    }
    profile(&record.context)?;
    limit(Some(record.max_correction_mm))?;
    Ok(record)
}

fn assess(record: &Feedback, step: f64) -> Result<Option<Report>, Fault> {
    let report = (!record.measurements.is_empty())
        .then(|| evaluate(&record.measurements, step))
        .transpose()?;
    validate_outcome(record.outcome, record.notes.as_deref(), report.as_ref())?;
    Ok(report)
}

fn retrieve(s: &Session, args: Value) -> Result<Value, Fault> {
    if let Some(id) = args["id"].as_str() {
        if args.as_object().is_none_or(|fields| fields.len() != 1) {
            return Err("supply id by itself to fetch feedback".into());
        }
        let mut stored = read(s, id)?;
        let record = parse_record(stored["payload"]["feedback"].take())?;
        let mut out = json!({"id":id,"sourceRevision":stored["sourceRevision"],"feedback":record});
        if let Some(report) = assess(&record, record.max_correction_mm)? {
            out["report"] = json!(report);
        }
        return Ok(out);
    }
    let mut tags = vec![TAG.to_owned()];
    if let Some(context) = args["context"].as_str() {
        tags.push(profile(context)?);
    }
    if let Some(raw) = args.get("outcome") {
        let outcome: Outcome = serde_json::from_value(raw.clone())?;
        tags.push(outcome.tag().into());
    }
    let mut filter = json!({"tags":tags});
    for key in ["query", "limit"] {
        if let Some(value) = args.get(key) {
            filter[key] = value.clone();
        }
    }
    intelligence::run(s, "retrieve_designs", filter)
}

fn apply(s: &Session, mut args: Value) -> Result<Value, Fault> {
    let data = match (args["id"].as_str(), args.get("feedback")) {
        (None, Some(_)) => args["feedback"].take(),
        (Some(id), None) => read(s, id)?["payload"]["feedback"].take(),
        _ => return Err("supply exactly one of feedback or id".into()),
    };
    let record = parse_record(data)?;
    if args["context"] != record.context {
        return Err("feedback context does not match this process and design".into());
    }
    let step = limit(args["maxCorrectionMm"].as_f64())?.min(record.max_correction_mm);
    let report =
        assess(&record, step)?.ok_or("a qualitative outcome has no dimensional correction")?;
    if !report.blocked.is_empty() || (report.pass && record.outcome == Outcome::Rejected) {
        return Err(Fault {
            code: "feedback_blocked".into(),
            message: "No automatic correction. Review the reported limits and trial notes.".into(),
            report: Some(json!(report)),
        });
    }
    let design = match (args.get("parameters"), args.get("design")) {
        (None, Some(_)) => Some(args["design"].take()),
        (Some(_), None) => None,
        _ => return Err("supply exactly one of parameters or design".into()),
    };
    let mut parameters = match &design {
        Some(document) => {
            crate::cad::tools::run(s, "cad_history", json!({"design":document}))?;
            document["parameters"].clone()
        }
        None => {
            if args["parameters"]
                .as_object()
                .is_none_or(|fields| fields.values().any(|v| !v.is_number()))
            {
                return Err("parameters must be a map of numeric values in mm".into());
            }
            args["parameters"].take()
        }
    };
    for row in &record.measurements {
        let name = &row.parameter;
        let current = parameters[name]
            .as_f64()
            .ok_or_else(|| format!("{name} must be an existing numeric parameter"))?;
        if current != row.nominal() {
            return Err(format!(
                "stale measurement for {name}. Expected {} mm, found {current} mm",
                row.nominal()
            )
            .into());
        }
    }
    let applied = !report.overrides.is_empty();
    for (name, mm) in &report.overrides {
        parameters[name] = json!(mm);
    }
    let mut out = json!({"applied":applied,"requiresRetest":applied,"overrides":report.overrides,
        "parameters":parameters,"report":report});
    if let Some(doc) = design {
        out["design"] = if applied {
            crate::cad::tools::run(
                s,
                "edit_feature",
                json!({"design":doc,"overrides":report.overrides}),
            )?["design"]
                .take()
        } else {
            doc
        };
    }
    Ok(out)
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    match op {
        "validate_physical_prototype" => Ok(json!(evaluate(
            &rows(args["measurements"].take())?,
            limit(args["maxCorrectionMm"].as_f64())?
        )?)),
        "learn_from_feedback" => learn(s, args),
        "retrieve_feedback" => retrieve(s, args),
        "apply_feedback" => apply(s, args),
        _ => Err("unknown feedback tool".into()),
    }
}
