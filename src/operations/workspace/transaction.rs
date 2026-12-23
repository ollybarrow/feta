//! Prepare and evaluate an isolated scene, then publish in a single swap.
use crate::{
    operations::{
        self,
        assist::{self, checks, intent},
        Fault,
    },
    session::Session,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    op: String,
    args: Value,
}

fn candidate(
    s: &Session,
    steps: Vec<Step>,
    mut guards: usize,
) -> Result<(Session, Vec<Value>), Fault> {
    if !(1..=64).contains(&steps.len()) {
        return Err("expected 1 to 64 transaction steps".into());
    }
    let mut edits = 0;
    for step in &steps {
        if step.op == "model_recipe" {
            if step.args.get("fit").is_some() && steps.len() != 1 {
                return Err("a fitted model_recipe must be the only transaction step".into());
            }
            edits += step.args["steps"].as_array().map_or(1, Vec::len);
            guards += step.args["checks"].as_array().map_or(0, Vec::len);
        } else {
            edits += 1;
        }
    }
    if edits > 64 || guards > 16 {
        return Err(
            "expected at most 64 expanded edits and 16 checks and executable intents combined"
                .into(),
        );
    }
    let mut recipes = Vec::new();
    let mut next = Session::default();
    next.load(s.scene())?;
    for (index, step) in steps.into_iter().enumerate() {
        // Only in-memory changes can be rolled back. No file, worker, network,
        // undo stack or nested transaction operations are accepted here.
        let apply = || -> Result<(), Fault> {
            if !matches!(
                step.op.as_str(),
                "load" | "put" | "edit" | "remove" | "model_recipe"
            ) {
                return Err(
                    "transaction accepts only load, put, edit, remove and model_recipe".into(),
                );
            }
            if step.args.get("ifRevision").is_some() {
                return Err("supply ifRevision on the transaction".into());
            }
            let fields = operations::validate(&next, &step.op, step.args)?;
            if step.op == "model_recipe" {
                let proposal =
                    operations::modelling::recipe::evaluate(&next, Value::Object(fields))?;
                next = proposal.session;
                let mut record = proposal.report;
                record["index"] = json!(index);
                recipes.push(record);
            } else {
                operations::dispatch(&mut next, &step.op, fields)?;
            }
            Ok(())
        };
        if let Err(mut e) = apply() {
            e.message = format!("steps[{index}] {}: {}", step.op, e.message);
            let mut report = json!({"index":index,"op":step.op,"applied":0,"revision":s.revision});
            if step.op == "model_recipe" {
                if let Some(reason) = e.report.take() {
                    report["recipe"] = reason;
                }
            }
            e.report = Some(report);
            return Err(e);
        }
    }
    Ok((next, recipes))
}

// Compare actual named sources after all steps, including replaced and
// removed parts. A transient change undone inside a batch has no dependents.
fn changed(before: &Session, after: &Session) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for scene in [before, after] {
        for mesh in scene.meshes() {
            if before.part(&mesh.name) != after.part(&mesh.name) {
                names.insert(mesh.name.clone());
            }
        }
    }
    names
}

fn impact(
    next: &Session,
    mut args: Value,
    names: &BTreeSet<String>,
    intents: Option<&Value>,
) -> Result<Value, Fault> {
    let fields = args.as_object_mut().ok_or("expected impact options")?;
    if fields
        .keys()
        .any(|k| !matches!(k.as_str(), "plans" | "links" | "artifacts"))
    {
        return Err(
            "impact accepts only plans, links and artifacts. Supply intents on the transaction"
                .into(),
        );
    }
    if names.is_empty() {
        return Ok(json!({"skipped":true,"reason":"No part definitions changed."}));
    }
    if let Some(items) = intents {
        fields.insert("intents".into(), items.clone());
    }
    fields.insert("parts".into(), json!(names));
    assist::run(next, "change_impact", args)
}

pub(super) fn stage(s: &mut Session, mut fields: Map<String, Value>) -> Result<Value, Fault> {
    let dry = fields.get("dryRun").is_some_and(|v| v == true);
    let preview = fields.get("preview").is_some_and(|v| v == true);
    let intents = fields.remove("intents");
    let mut specs = match fields.remove("checks") {
        Some(Value::Array(rows)) if !rows.is_empty() => rows,
        None => Vec::new(),
        _ => return Err("checks must contain at least one acceptance check".into()),
    };
    if let Some(items) = intents.as_ref() {
        let Value::Array(guards) = intent::guards(items)? else {
            return Err("expected intent checks".into());
        };
        specs.extend(guards);
    }
    let steps: Vec<Step> = operations::required(&mut fields, "steps")?;
    let count = steps.len();
    let (mut next, recipes) = candidate(s, steps, specs.len())?;
    if let Some(items) = intents.as_ref() {
        intent::require_parts(&next, items)?;
    }
    let results = if specs.is_empty() {
        Vec::new()
    } else {
        checks::evaluate(&next, &Value::Array(specs))?
    };
    let pass = results.iter().chain(&recipes).all(|r| r["pass"] == true);
    let commit = pass && !dry;
    let names = changed(s, &next);
    next.revision = s.revision + u64::from(commit);
    let mut result = if commit { next.summary() } else { s.summary() };
    if !commit {
        let mut details = next.summary();
        details.as_object_mut().unwrap().remove("revision");
        result["candidate"] = details;
    }
    result["pass"] = json!(pass);
    result["committed"] = json!(commit);
    result["dryRun"] = json!(dry);
    result["applied"] = json!(if commit { count } else { 0 });
    result["changedParts"] = json!(names);
    result["checks"] = Value::Array(results);
    if !recipes.is_empty() {
        result["recipes"] = Value::Array(recipes);
    }
    if let Some(opts) = fields.remove("impact") {
        result["impact"] = impact(&next, opts, &names, intents.as_ref())?;
    }
    if preview {
        let mut pic = operations::render::run(&next, Map::new())?;
        result["pngBase64"] = pic["pngBase64"].take();
    }
    if commit {
        *s = next;
    }
    Ok(result)
}
