//! Infer a motion plan from static world-space geometry without parsing part names.
mod builder;
mod drives;
mod fork;
mod geometry;
mod prepare;
pub use prepare::prepare;
pub mod rolling;
mod swing;
pub mod transmission;
use crate::model::Mesh;
use builder::Builder;
use geometry::{dot, sub, Frame};
use rolling::Wheel;
use serde_json::{json, Value};

/// Output a reviewable assembly graph and optional editable motion proposal.
/// A negative inference leaves the input static.
pub fn analyze(meshes: &[Mesh]) -> Result<(Value, Option<Value>), String> {
    if meshes.is_empty()
        || meshes.len() > 4096
        || meshes
            .iter()
            .any(|m| m.positions.is_empty() || m.positions.iter().flatten().any(|v| !v.is_finite()))
    {
        return Err("analysis requires 1..4096 nonempty meshes with finite positions".into());
    }
    let mut b = Builder::new(meshes);
    let drives = transmission::detect(meshes);
    if drives.len() > 32 {
        return Err("too many candidate transmissions, isolate one assembly".into());
    }
    drives::bind(&mut b, &drives);
    let mut wheels = rolling::detect(meshes);
    wheels.retain(|w| !w.members.iter().any(|i| b.used.contains(i)));
    if wheels.len() > 32 {
        return Err("too many wheel candidates, isolate one assembly".into());
    }
    let mut parents = vec![None; wheels.len()];
    if let [one, two] = wheels.as_slice() {
        let delta = sub(one.center, two.center);
        if dot(delta, one.axis).abs() < one.radius.min(two.radius) * 0.27 {
            if let (Some(f), Some(r)) = (Frame::new(one, two), Frame::new(two, one)) {
                let a = f.describe(meshes);
                let z = r.describe(meshes);
                let candidates = [fork::detect(f, &a), fork::detect(r, &z)];
                match candidates {
                    [Some(front), None] => {
                        parents[0] = Some(front.bind(&mut b, f, one, &a));
                        parents[1] = swing::bind(&mut b, r, two, &z);
                    }
                    [None, Some(front)] => {
                        parents[1] = Some(front.bind(&mut b, r, two, &z));
                        parents[0] = swing::bind(&mut b, f, one, &a);
                    }
                    [Some(_), Some(_)] => b.warnings.push(
                        "Both ends have fork-like members. Front direction is ambiguous.".into(),
                    ),
                    _ => {}
                }
            }
        }
    }
    for (i, w) in wheels.iter().enumerate() {
        let name = format!("wheel{}", i + 1);
        let parent = parents[i].as_deref();
        b.features.push(json!({"kind":"wheel","id":name,"axis":w.axis,"center":w.center,
            "radius":w.radius,"width":w.width,"confidence":w.confidence,"parent":parent,
            "parts":b.names(&w.members),"evidence":"Rotational symmetry with compatible support geometry"}));
        b.joint(
            json!({"id":name,"kind":"hinge","axis":w.axis,"pivot":w.center,"keys":[[0,0],[6,720]]}),
            &w.members,
            parent,
            719.,
        );
    }
    if !wheels.is_empty() {
        b.warnings.push("Wheel direction and demonstration speed are assumed. A shared mesh may contain hardware with different motion.".into());
    }
    if b.parameters.get("steer").is_some() {
        for factor in [0.75, 0.5, 0.3] {
            let mut attempt = json!({});
            for (key, v) in b.parameters.as_object().unwrap() {
                attempt[key] = json!(v.as_f64().unwrap() * factor);
            }
            b.repairs.push(attempt);
        }
    }
    Ok(b.finish())
}

fn guard_check(b: &mut Builder, w: &Wheel, ids: &[usize]) {
    let outer: Vec<_> = w
        .members
        .iter()
        .copied()
        .filter(|&i| {
            b.meshes[i].positions.iter().any(|p| {
                let d = sub(p.map(f64::from), w.center);
                dot(d, d) - dot(d, w.axis).powi(2) > (w.radius * 0.88).powi(2)
            })
        })
        .collect();
    b.gap(&outer, ids, w.radius);
}
