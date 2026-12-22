//! Replay scene proposals against isolated, validated geometry. Never call
//! the general dispatcher from a recipe, even for read-only operations.
mod groups;
mod schema;

use super::{apply, input_scene, Fault, Result, Session};
use crate::{
    operations::{self, assist::checks},
    params,
};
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
}

pub(in crate::operations) struct Proposal {
    pub session: Session,
    pub report: Value,
    scene: Value,
}

fn names(s: &Session) -> Vec<String> {
    s.meshes().into_iter().map(|m| m.name.clone()).collect()
}

fn step(
    input: &Session,
    raw: Value,
    groups: &mut Groups,
    index: usize,
) -> Result<(Session, Value, Value)> {
    if !raw.is_object() {
        return Err("expected a recipe step object".into());
    }
    for k in ["use", "saveAs", "capture"] {
        if raw.get(k).is_some_and(Value::is_null) {
            return Err(format!("{k} cannot be null").into());
        }
    }
    let mut step: Step = serde_json::from_value(raw)?;
    if !schema::OPERATIONS.contains(&step.op) {
        return Err("expected a scene editing operation in model_recipe".into());
    }
    if step.args.get("scene").is_some() || step.args.get("ifRevision").is_some() {
        return Err("supply scene and ifRevision on the recipe, not on its steps".into());
    }
    groups.expand(&mut step)?;
    step.args = Value::Object(operations::validate(input, &step.op, step.args)?);
    let (mut result, session) = apply(input, &step.op, &step.args)?;
    let after = names(&session);
    let mut report = groups.record(&step, &names(input), &after)?;
    report["index"] = json!(index);
    report["op"] = json!(step.op);
    report["partCount"] = json!(after.len());
    report["bakedParts"] = result["bakedParts"].take();
    Ok((session, result["scene"].take(), report))
}

pub(in crate::operations) fn evaluate(input: &Session, mut args: Value) -> Result<Proposal> {
    let overrides = match args.as_object_mut().and_then(|o| o.remove("overrides")) {
        Some(value) => serde_json::from_value(value)?,
        None => BTreeMap::new(),
    };
    let (mut plan, parameters) = params::resolve(&args, &overrides)?;
    let mut current = input_scene(&mut plan)?;
    let steps = plan["steps"].take();
    let Value::Array(steps) = steps else {
        return Err("steps must be an array".into());
    };
    if !(1..=32).contains(&steps.len()) {
        return Err("expected 1 to 32 recipe steps".into());
    }
    let mut groups = Groups::default();
    let mut reports = Vec::with_capacity(steps.len());
    let mut scene = Value::Null;
    for (index, raw) in steps.into_iter().enumerate() {
        let op = raw["op"].as_str().unwrap_or("?").to_owned();
        let result = step(current.as_ref().unwrap_or(input), raw, &mut groups, index);
        let (next, wire, report) = result.map_err(|mut e| {
            e.message = format!("steps[{index}] {op}: {}", e.message);
            e.report = Some(json!({"index":index,"op":op,"applied":0}));
            e
        })?;
        current = Some(next);
        reports.push(report);
        scene = wire;
    }
    let session = current.expect("at least one recipe step");
    let checks = match plan.get("checks") {
        Some(specs) => checks::evaluate(&session, specs)?,
        None => vec![],
    };
    let pass = checks.iter().all(|row| row["pass"] == true);
    let report = json!({"pass":pass,"parameters":parameters,"steps":reports,
        "selections":groups.selections(),"checks":checks});
    Ok(Proposal {
        session,
        report,
        scene,
    })
}

pub(in crate::operations) fn run(s: &Session, _: &str, args: Value) -> Result<Value> {
    let Proposal {
        mut report, scene, ..
    } = evaluate(s, args)?;
    if report["pass"] == true {
        report["scene"] = scene;
    }
    Ok(report)
}
