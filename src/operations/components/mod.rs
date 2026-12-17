//! Dimensioned components are ordinary CAD documents. Keep all relationships
//! in the document so editing a parameter also rechecks the fit constraints.
mod brackets;
mod builder;
mod fasteners;
mod fittings;
mod hinges_and_rails;
mod mounts;
mod retainers;
mod rotary;
mod shafts;
mod supports;

use super::{tool, Fault};
use crate::session::Session;
use builder::{add, half, scale, sub, Part};
use serde_json::{json, Value};

struct Recipe {
    name: &'static str,
    description: &'static str,
    // Each field and its example value define a required dimension in mm.
    // The exception, count, drives an integer CAD pattern.
    inputs: &'static [(&'static str, f64)],
    build: fn(&mut Part),
}

fn recipes() -> impl Iterator<Item = &'static Recipe> {
    [
        fasteners::PARTS,
        retainers::PARTS,
        rotary::PARTS,
        shafts::PARTS,
        brackets::PARTS,
        mounts::PARTS,
        hinges_and_rails::PARTS,
        fittings::PARTS,
        supports::PARTS,
    ]
    .into_iter()
    .flatten()
}

pub(super) fn descriptors() -> Vec<Value> {
    recipes()
        .map(|recipe| {
            let mut fields = json!({});
            let mut args = json!({});
            let mut required = Vec::new();
            for &(key, example) in recipe.inputs {
                required.push(key);
                if key == "count" {
                    fields[key] = json!({"type":"integer","minimum":2,"maximum":128});
                    args[key] = json!(example as usize);
                } else {
                    fields[key] = json!({"type":"number","exclusiveMinimum":0});
                    args[key] = json!(example);
                }
            }
            let description = format!(
                "{} Returns an editable CAD design in mm.",
                recipe.description
            );
            let mut descriptor = tool(recipe.name, &description, fields, &required);
            descriptor["inputSchema"]["examples"] = json!([args]);
            descriptor
        })
        .collect()
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let recipe = recipes()
        .find(|r| r.name == op)
        .ok_or("unknown component")?;
    let mut part = Part {
        parameters: args,
        constraints: Vec::new(),
        features: Vec::new(),
        outputs: Vec::new(),
    };
    for &(key, _) in recipe.inputs {
        let reference = format!("${key}");
        if key == "count" {
            // CAD validates the pattern count too. Reject zero before
            // evaluating formulas for the spacing of adjacent instances.
            if !part.parameters[key]
                .as_u64()
                .is_some_and(|v| (2..=128).contains(&v))
            {
                return Err("count must be an integer from 2 to 128".into());
            }
            part.less("Pattern has multiple members", 1, reference);
        } else {
            part.less(&format!("{key} is positive"), 0, reference);
        }
    }
    (recipe.build)(&mut part);
    if part.outputs.is_empty() {
        let id = part
            .features
            .last()
            .and_then(|f| f["id"].as_str())
            .ok_or("missing component output")?;
        part.outputs.push(id.into());
    }
    let name = op.trim_start_matches("make_").replace('_', " ");
    let design = json!({"version":1, "name":name, "units":"mm",
        "parameters":part.parameters, "constraints":part.constraints,
        "features":part.features, "outputs":part.outputs});
    let history = crate::cad::tools::run(s, "cad_history", json!({"design":design}))?;
    Ok(json!({
        "design":design, "units":"mm", "parameters":history["parameters"],
        "outputs":history["outputs"],
        "assumptions":[recipe.description,
            "Nominal geometry with plain shanks and bores. Threads and production tolerances are omitted.",
            "CAD history checked. Run cad_build or cad_rebuild to verify solids."]
    }))
}
