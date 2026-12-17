use super::{Fault, Request, Values, Variant, MAX_VARIANTS};
use crate::model::valid_name;
use crate::{
    params,
    project::{self, Snapshot},
};
use std::collections::BTreeSet;

fn grid(req: &Request) -> Result<Vec<Variant>, Fault> {
    if !(1..=8).contains(&req.variables.len()) {
        return Err("supply 1 to 8 variables as arrays of numeric settings".into());
    }
    let mut rows = vec![Values::new()];
    for (name, values) in &req.variables {
        if values.is_empty() || values.len() > MAX_VARIANTS / rows.len() {
            return Err("supply 2 to 64 combinations in the variable grid".into());
        }
        for (i, v) in values.iter().enumerate() {
            if values[..i].contains(v) {
                return Err(format!("duplicate setting for variable {name:?}").into());
            }
        }
        let mut next = Vec::new();
        for row in rows {
            for v in values {
                let mut settings = row.clone();
                settings.insert(name.clone(), *v);
                next.push(settings);
            }
        }
        rows = next;
    }
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(index, overrides)| Variant {
            name: format!("variant-{}", index + 1),
            overrides: Some(overrides),
            scene: None,
        })
        .collect())
}

pub(super) fn candidates(req: &mut Request, optimise: bool) -> Result<Vec<Variant>, Fault> {
    let variants = if optimise {
        grid(req)?
    } else {
        std::mem::take(&mut req.variants)
    };
    if !(2..=MAX_VARIANTS).contains(&variants.len()) || req.objectives.is_empty() {
        return Err("compare 2 to 64 variants with at least one objective".into());
    }
    let mut names = BTreeSet::new();
    let mut parametric = false;
    for candidate in &variants {
        if !valid_name(&candidate.name) || !names.insert(candidate.name.to_lowercase()) {
            return Err("each variant needs a unique name".into());
        }
        if candidate.overrides.is_some() == candidate.scene.is_some() {
            return Err("each variant needs exactly one of scene or overrides".into());
        }
        if let Some(settings) = &candidate.overrides {
            let plan = req
                .plan
                .as_ref()
                .ok_or("overrides require a parametric plan")?;
            parametric = true;
            for key in settings.keys() {
                if !plan["parameters"][key].is_number() {
                    return Err(
                        format!("override {key:?} must name a numeric parameter input").into(),
                    );
                }
            }
        }
    }
    if !parametric && (req.plan.is_some() || !req.groups.is_empty()) {
        return Err("plan and groups apply only to override variants".into());
    }
    Ok(variants)
}

pub(super) fn build(
    source: &Snapshot,
    req: &Request,
    candidate: &Variant,
) -> Result<Snapshot, Fault> {
    if let Some(scene) = &candidate.scene {
        let model = Snapshot {
            scene: scene.clone(),
            groups: Default::default(),
        };
        project::validate(&model)?;
        return Ok(model);
    }
    let (model, _) = params::variant(
        source,
        req.plan.as_ref().ok_or("missing plan")?,
        candidate.overrides.as_ref().ok_or("missing overrides")?,
    )?;
    Ok(model)
}
