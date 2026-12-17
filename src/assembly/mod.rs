//! Directed rigid mates. Resolve every reference before its dependants and
//! allocate each degree of freedom only once, even across a rigid group.
mod bodies;
mod mates;
mod pose;
mod report;
#[cfg(test)]
mod tests;
use crate::{
    model::{
        self,
        math::{add, sub, V},
        Scene,
    },
    session::Session,
};
use bodies::Bodies;
use mates::{measure_group, Bounds, Mate, Measured, Relation};
use pose::Pose;
pub use report::{exploded, instructions};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    #[serde(default)]
    groups: BTreeMap<String, Vec<String>>,
    mates: Vec<Mate>,
    #[serde(default)]
    explode_mm: BTreeMap<String, V>,
    tolerance_mm: Option<f64>,
}

pub fn solve(base: &Session, plan: &Value) -> Result<(Scene, Value), String> {
    let raw = plan;
    let plan: Plan =
        serde_json::from_value(plan.clone()).map_err(|e| format!("assembly plan: {e}"))?;
    let tolerance = plan.tolerance_mm.unwrap_or(0.001);
    if plan.version != 1
        || !(1..=1536).contains(&plan.mates.len())
        || !(1e-7..=1.).contains(&tolerance)
    {
        return Err("expected version 1, 1..1536 mates and tolerance_mm in 0.0000001..1".into());
    }
    let mut scene = base.scene();
    let meshes = base.meshes();
    let bodies = Bodies::new(&scene, plan.groups)?;
    let mut measured: Measured = scene
        .parts
        .iter()
        .zip(&meshes)
        .map(|(p, m)| (p.name.clone(), Bounds::of(p, m)))
        .collect();
    for (name, parts) in &bodies.members {
        measured.insert(name.clone(), measure_group(parts, &measured));
    }
    let initial = measured.clone();
    let mut pending = bodies.schedule(&plan.mates)?;
    let mut offsets = BTreeMap::new();
    for (name, v) in &plan.explode_mm {
        let body = bodies.resolve(name)?;
        if !pending.contains_key(body) || offsets.insert(body, *v).is_some() {
            return Err(format!(
                "explode_mm requires a moving body named only once: {name:?}"
            ));
        }
    }
    let fixed: Vec<_> = bodies
        .members
        .keys()
        .filter(|k| !pending.contains_key(k.as_str()))
        .collect();
    let mut poses = BTreeMap::new();
    let mut steps = vec![];
    let mut results = vec![Value::Null; plan.mates.len()];
    let mut baked = vec![];
    let mut max_residual = 0_f64;
    while !pending.is_empty() {
        let body = pending
            .iter()
            .find(|(_, rules)| {
                rules.iter().all(|&i| {
                    !pending.contains_key(bodies.owner[&plan.mates[i].reference].as_str())
                })
            })
            .map(|(&body, _)| body)
            .ok_or_else(|| format!("cycle in assembly mates among {:?}", pending.keys()))?;
        let rules = pending.remove(body).unwrap();
        let parts = &bodies.members[body];
        let mut references = BTreeSet::new();
        let mut pose = Pose::IDENTITY;
        let mut snap = None;
        for &index in &rules {
            let m = &plan.mates[index];
            let parent = bodies.resolve(&m.reference)?;
            references.insert(parent);
            if let Relation::Snap {
                at_mm,
                reference_at_mm,
                rotation_deg,
            } = m.relation
            {
                let reference = poses.get(parent).copied().unwrap_or(Pose::IDENTITY);
                let src = add(initial[&m.target].center(), at_mm);
                let dst = reference.point(add(initial[&m.reference].center(), reference_at_mm));
                pose = reference.rotated(rotation_deg);
                pose.offset = sub(dst, pose.vector(src));
                snap = Some((src, dst));
            } else {
                let delta = m
                    .translation(&measured)
                    .map_err(|e| format!("mate {}: {e}", index + 1))?;
                pose.offset = add(pose.offset, delta);
            }
        }
        if !pose.offset.into_iter().all(|x| x.abs() <= 2e12) {
            return Err(format!("translation of {body:?} exceeds model bounds"));
        }
        for p in parts {
            let i = bodies.indices[p];
            let part = &mut scene.parts[i];
            if pose.apply(part, meshes[i]) {
                baked.push(p);
            }
            measured.insert(p.clone(), Bounds::of(part, &model::generate(part)?));
        }
        measured.insert(body.to_owned(), measure_group(parts, &measured));
        for &index in &rules {
            let m = &plan.mates[index];
            let delta = if let Some((src, dst)) = snap {
                // A datum may be off the surface. Recheck the assembled
                // point at the precision of the generated mesh.
                sub(
                    pose.point(src)
                        .map(|v| f64::from((v / 1000.) as f32) * 1000.),
                    dst,
                )
            } else {
                m.translation(&measured)?
            };
            let residual = delta[0].hypot(delta[1]).hypot(delta[2]);
            if !residual.is_finite() || residual > tolerance {
                return Err(format!(
                    "mate {} on {body:?} residual {residual} mm exceeds {tolerance} mm",
                    index + 1
                ));
            }
            max_residual = max_residual.max(residual);
            results[index] =
                json!({"mate":raw["mates"][index],"residual_mm":residual,"step":steps.len()+1});
        }
        poses.insert(body, pose);
        let references: Vec<_> = references.into_iter().collect();
        let instruction = format!("Place {body} relative to {}.", references.join(", "));
        steps.push(json!({
            "target": body,
            "parts": parts,
            "references": references,
            "instruction": instruction,
            "offset_mm": pose.offset,
            "axes": pose.axes,
            "explode_mm": offsets.get(body).copied().unwrap_or_default(),
            "mate_numbers": rules.iter().map(|i| i + 1).collect::<Vec<_>>()
        }));
    }
    let warnings: Vec<_> = baked
        .iter()
        .map(|name| format!("Converted {name:?} to an indexed mesh to preserve its rotation."))
        .collect();
    let report = json!({
        "pass": true,
        "warnings": warnings,
        "fixed": fixed,
        "steps": steps,
        "mates": results,
        "max_residual_mm": max_residual,
        "tolerance_mm": tolerance,
        "converted_to_mesh": baked
    });
    Ok((scene, report))
}
