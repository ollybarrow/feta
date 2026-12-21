//! Deterministic rest-space articulation and sampled motion tests.
mod checks;
mod clearance;
pub mod editor;
pub mod envelope;
pub mod ik;
pub mod joint_path;
mod plan;
pub mod review;
mod rig;
pub mod route;
mod solver;
use solver::solve;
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
