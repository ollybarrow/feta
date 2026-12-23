//! Replay scene proposals against isolated, validated geometry. Never call
//! the general dispatcher from a recipe, even for read-only operations.
mod calibration;
mod draft;
mod generators;
mod groups;
mod schema;

use super::{apply, input_scene, Fault, Result, Session};
use crate::{
    operations::{self, assist::checks},
    params,
};
use draft::Draft;
use groups::Groups;
pub(in crate::operations) use schema::descriptors;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Step {
    op: String,
    args: Value,
    #[serde(rename = "use")]
    use_group: Option<String>,
    save_as: Option<String>,
    capture: Option<String>,
    replace: Option<bool>,
}

pub(in crate::operations) struct Proposal {
    pub session: Session,
    pub report: Value,
}

fn names(s: &Session) -> Vec<String> {
    s.meshes().into_iter().map(|m| m.name.clone()).collect()
}

fn step(draft: &mut Draft<'_>, raw: Value, groups: &mut Groups, index: usize) -> Result<Value> {
    if !raw.is_object() {
        return Err("expected a recipe step object".into());
    }
    for k in ["use", "saveAs", "capture", "replace"] {
        if raw.get(k).is_some_and(Value::is_null) {
            return Err(format!("{k} cannot be null").into());
        }
    }
    let mut step: Step = serde_json::from_value(raw)?;
    if !schema::OPERATIONS.contains(&step.op) {
        return Err("expected a supported scene edit or part generator in model_recipe".into());
    }
    if step.args.get("scene").is_some() || step.args.get("ifRevision").is_some() {
        return Err("supply scene and ifRevision on the recipe, not on its steps".into());
    }
    if step.use_group.is_some() && generators::find(&step.op).is_some() {
        return Err("part generators take a name instead of a selection".into());
    }
    let input = draft.session();
    groups.expand(&mut step)?;
    step.args = Value::Object(operations::validate(input, &step.op, step.args)?);
    let before = names(input);
    let info = draft.edit(&step)?;
    let after = names(draft.session());
    let mut report = groups.record(&step, &before, &after)?;
    report["index"] = json!(index);
    report["op"] = json!(step.op);
    report["partCount"] = json!(after.len());
    if let Value::Object(fields) = info {
        report.as_object_mut().unwrap().extend(fields);
    }
    Ok(report)
}

pub(in crate::operations) fn evaluate(input: &Session, mut args: Value) -> Result<Proposal> {
    let overrides = match args.as_object_mut().and_then(|o| o.remove("overrides")) {
        Some(value) => serde_json::from_value(value)?,
        None => BTreeMap::new(),
    };
    let (mut proposal, guards) = match args.as_object_mut().and_then(|o| o.remove("fit")) {
        Some(fit) => calibration::fit(input, &args, overrides, fit)?,
        None => build(input, &args, &overrides)?,
    };
    let checks = match guards {
        Some(specs) => checks::evaluate(&proposal.session, &specs)?,
        None => vec![],
    };
    if checks.iter().any(|row| row["pass"] != true) {
        proposal.report["pass"] = json!(false);
    }
    proposal.report["checks"] = Value::Array(checks);
    Ok(proposal)
}

type Candidate = (Proposal, Option<Value>);

fn build(input: &Session, args: &Value, overrides: &BTreeMap<String, f64>) -> Result<Candidate> {
    let (mut plan, parameters) = params::resolve(args, overrides)?;
    let seed = input_scene(&mut plan)?;
    let locks = plan.as_object_mut().and_then(|p| p.remove("lockParts"));
    let mut draft = Draft::new(input, seed, locks)?;
    let steps = plan["steps"].take();
    let Value::Array(steps) = steps else {
        return Err("steps must be an array".into());
    };
    if !(1..=32).contains(&steps.len()) {
        return Err("expected 1 to 32 recipe steps".into());
    }
    let mut groups = Groups::default();
    let mut reports = Vec::with_capacity(steps.len());
    for (index, raw) in steps.into_iter().enumerate() {
        let op = raw["op"].as_str().unwrap_or("?").to_owned();
        let result = step(&mut draft, raw, &mut groups, index);
        let report = result.map_err(|mut e| {
            e.message = format!("steps[{index}] {op}: {}", e.message);
            let mut detail = json!({"index":index,"op":op,"applied":0});
            if let Some(report) = e.report.take() {
                detail["cause"] = report;
            }
            e.report = Some(detail);
            e
        })?;
        reports.push(report);
    }
    let session = draft.finish();
    let report = json!({"pass":true,"parameters":parameters,"steps":reports,
        "selections":groups.selections()});
    let guards = plan.as_object_mut().and_then(|o| o.remove("checks"));
    Ok((Proposal { session, report }, guards))
}

pub(in crate::operations) fn run(s: &Session, _: &str, args: Value) -> Result<Value> {
    let Proposal {
        mut report,
        session,
    } = evaluate(s, args)?;
    if report["pass"] == true {
        report["scene"] = serde_json::to_value(session.scene())?;
    }
    Ok(report)
}
