use super::{
    evaluate, intelligence, json, limit, profile, validate_outcome, validate_rows, Fault, Feedback,
    Outcome, Report, Session, Value, TAG,
};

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

pub(super) fn retrieve(s: &Session, args: Value) -> Result<Value, Fault> {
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

pub(super) fn apply(s: &Session, mut args: Value) -> Result<Value, Fault> {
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
