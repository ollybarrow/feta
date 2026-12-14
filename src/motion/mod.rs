//! Deterministic rest-space articulation and sampled motion tests.
mod checks;
mod clearance;
mod plan;
mod rig;
mod targets;
#[cfg(test)]
mod tests;
mod timeline;
use targets::Targets;
mod transform;

use crate::{
    animation, glb, params,
    project::{self, Snapshot},
};
use plan::Plan;
use rig::Rig;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub type Bindings = BTreeMap<String, f64>;
pub struct Output<T = Snapshot> {
    pub report: Value,
    pub model: Option<Vec<u8>>,
    pub plan: Value,
    pub snapshot: T,
}

mod policy;
use policy::policy;
fn motion(mut resolved: Value) -> Result<Plan, String> {
    let obj = resolved.as_object_mut().ok_or("expected plan object")?;
    obj.remove("dimensions");
    obj.remove("edits");
    obj.remove("constraints");
    serde_json::from_value(resolved).map_err(|e| format!("motion plan: {e}"))
}
/// Delivery profile for an animated native scene.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClipFormat {
    Packed,
    Standard,
    Fbx,
}

/// Try the requested bindings, then explicit alternatives in author order.
/// Failed motion tests publish diagnostics without a deliverable GLB.
pub fn animate(
    source: &Snapshot,
    spec: &Value,
    inputs: &Bindings,
    repair: bool,
    standard: bool,
) -> Result<Output, String> {
    let format = if standard {
        ClipFormat::Standard
    } else {
        ClipFormat::Packed
    };
    animate_as(source, spec, inputs, repair, format)
}

/// Share the same joint evaluation, checks and repair policy across formats.
pub fn animate_as(
    source: &Snapshot,
    spec: &Value,
    inputs: &Bindings,
    repair: bool,
    format: ClipFormat,
) -> Result<Output, String> {
    let (initial, _) = params::resolve(spec, inputs)?;
    let snapshot = params::apply(source, &initial)?;
    let session = project::portable_session(&snapshot)?;
    let meshes = session.meshes();
    if format == ClipFormat::Fbx {
        crate::exchange::check_size(&meshes)?;
    }
    // Surface checks for FBX use the same unquantized source vertices.
    let (base, triangles) = if format != ClipFormat::Packed {
        (
            glb::standard(&meshes)?,
            meshes.iter().map(|m| m.indices.len() / 3).sum(),
        )
    } else {
        let (b, t, _) = glb::packed_with_counts(&meshes)?;
        (b, t)
    };
    let input = Input {
        targets: Targets::Native(&snapshot),
        base: &base,
        triangles,
        count: meshes.len(),
        profile: match format {
            ClipFormat::Packed => "packed",
            ClipFormat::Standard => "standard",
            ClipFormat::Fbx => "fbx",
        },
        fbx_meshes: (format == ClipFormat::Fbx).then_some(&meshes),
    };
    let Output {
        report,
        model,
        plan,
        ..
    } = solve(input, spec, inputs, repair)?;
    Ok(Output {
        report,
        model,
        plan,
        snapshot,
    })
}

struct Input<'a> {
    targets: Targets<'a>,
    base: &'a [u8],
    triangles: usize,
    count: usize,
    profile: &'static str,
    fbx_meshes: Option<&'a [&'a crate::model::Mesh]>,
}

/// Animate imported geometry without changing its vertex data, materials or UVs.
pub fn animate_glb(
    base: &[u8],
    meshes: &[crate::model::Mesh],
    spec: &Value,
    inputs: &Bindings,
    repair: bool,
) -> Result<Output<()>, String> {
    if ["dimensions", "edits", "constraints"]
        .iter()
        .any(|k| spec.get(*k).is_some())
    {
        return Err("geometry edits need an editable native source".into());
    }
    let input = Input {
        targets: Targets::Imported(meshes.iter().map(|m| (m.name.as_str(), m)).collect()),
        base,
        triangles: meshes.iter().map(|m| m.indices.len() / 3).sum(),
        count: meshes.len(),
        profile: "source",
        fbx_meshes: None,
    };
    solve(input, spec, inputs, repair)
}

fn solve(
    input: Input,
    spec: &Value,
    inputs: &Bindings,
    repair: bool,
) -> Result<Output<()>, String> {
    let Input {
        targets,
        base,
        triangles,
        count,
        profile,
        fbx_meshes,
    } = input;
    let mut raw = spec.clone();
    let obj = raw.as_object_mut().ok_or("expected plan object")?;
    let repairs: Vec<Bindings> = serde_json::from_value(obj.remove("repairs").unwrap_or(json!([])))
        .map_err(|e| format!("repairs: {e}"))?;
    if repairs.len() > 16 || repairs.iter().any(Bindings::is_empty) {
        return Err("expected at most 16 nonempty repairs".into());
    }
    let (initial, _) = params::resolve(&raw, inputs)?;
    let fixed = policy(&initial);
    motion(initial.clone())?.prepare()?;
    let mut attempts = vec![];
    let mut model = None;
    let mut plan = raw.clone();
    let n = if repair { repairs.len() } else { 0 };
    for i in 0..=n {
        let mut args = inputs.clone();
        if i > 0 {
            args.extend(repairs[i - 1].clone());
        }
        let (resolved, values) = params::resolve(&raw, &args)?;
        if policy(&resolved) != fixed {
            return Err(format!(
                "repair {i} changed more than key values or drive coefficients"
            ));
        }
        let p = motion(resolved)?;
        let rig = Rig::build(&targets, &p)?;
        let joints = rig.summary();
        let results = checks::run(&targets, base, &rig, &p.checks)?;
        let ok = joints.iter().chain(&results).all(|v| v["pass"] == true);
        attempts.push(
            json!({"pass":ok,"parameters":values,"overrides":args,"samples":rig.times.len(),
            "duration":p.duration,"fps":p.fps,"joints":joints,"checks":results}),
        );
        if ok {
            let times = rig.times.iter().map(|&t| t as f32).collect::<Vec<_>>();
            let tracks = rig.states.into_iter().map(|s| s.track).collect::<Vec<_>>();
            model = Some(match fbx_meshes {
                Some(meshes) => crate::exchange::animated_fbx(meshes, &p.name, &times, &tracks)?,
                None => animation::encode(base, &p.name, &times, &tracks)?,
            });
            for (k, v) in args {
                plan["parameters"][k] = json!(v);
            }
            break;
        }
    }
    if model.is_some()
        && serde_json::to_vec(&plan).map_err(|e| e.to_string())?.len() as u64
            > project::MAX_PROJECT_INPUT
    {
        return Err("accepted motion plan exceeds replay limit of 16 MiB".into());
    }
    let report = json!({"pass":model.is_some(),"repaired":model.is_some() && attempts.len()>1,
        "profile":profile,"triangles":triangles,"parts":count,
        "bytes":model.as_ref().map(Vec::len),"attempts":attempts});
    Ok(Output {
        report,
        model,
        plan,
        snapshot: (),
    })
}
