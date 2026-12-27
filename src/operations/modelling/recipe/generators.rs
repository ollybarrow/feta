//! Only single-part, in-memory constructors belong here. Reuse their
//! measurements and validation without invoking the general dispatcher.
use super::{Fault, Result, Session, Step, Value};
use crate::{
    model::Part,
    operations::{extrude_profile, fit_surface, revolve_profile, sweep_tube},
};
use serde_json::json;

type Generator = fn(&Session, &str, Value) -> Result<Value>;

pub(super) const TOOLS: &[(&str, Generator)] = &[
    ("extrude_profile", extrude_profile::run),
    ("revolve_profile", revolve_profile::run),
    ("sweep_tube", sweep_tube::run),
    ("fit_surface", fit_surface::run),
    ("fit_surface_views", fit_surface::run),
    ("fit_solid_sections", fit_surface::run),
    ("fit_surface_sections", fit_surface::run),
];

pub(super) fn find(op: &str) -> Option<Generator> {
    TOOLS.iter().find(|(name, _)| *name == op).map(|&(_, f)| f)
}

pub(super) fn generate(input: &Session, step: &Step, generate: Generator) -> Result<(Part, Value)> {
    let name = step.args["name"].as_str().ok_or("expected a part name")?;
    let prior = input.part(name);
    match (prior.is_some(), step.replace.unwrap_or(false)) {
        (true, false) => {
            return Err(format!(
                "part {name:?} already exists. Set replace:true on this step to revise it"
            )
            .into())
        }
        (false, true) => return Err(format!("cannot replace missing part {name:?}").into()),
        _ => {}
    }
    let mut result = generate(input, &step.op, step.args.clone())?;
    if result["pass"] == false {
        let report = result["report"].take();
        let reason = report["reason"].as_str().unwrap_or("fit missed tolerance");
        let mut fault = Fault::from(format!("part {name:?}: {reason}"));
        fault.report = Some(report);
        return Err(fault);
    }
    let mut part: Part = serde_json::from_value(result["part"].take())?;
    if part.name != name {
        return Err("generated part name does not match its request".into());
    }
    if let Some(old) = prior {
        // Geometry changes keep the assigned finish, including position
        // protection requested by either the constructor or the old part.
        part.color.clone_from(&old.color);
        if let Some(mut finish) = old.material.clone() {
            finish.keep_positions |= part.material.as_ref().is_some_and(|m| m.keep_positions);
            part.material = Some(finish);
        }
    }
    let measurements = if matches!(
        step.op.as_str(),
        "fit_surface" | "fit_surface_views" | "fit_surface_sections" | "fit_solid_sections"
    ) {
        result["report"].take()
    } else {
        result["measurements"].take()
    };
    Ok((
        part,
        json!({"bakedParts":[],"generated":name,"replaced":prior.is_some(),"measurements":measurements}),
    ))
}
