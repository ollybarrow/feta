//! Convert an articulated clip into a reusable, conservative layout keep-out.
mod grid;
mod merge;
mod sweep;

use super::{
    editor,
    plan::select,
    route::{self, Bounds},
    transform::{add, scale, sub, V},
    Plan, Rig, Targets,
};
use crate::{glb, inspect::import::Imported, project::Snapshot, session::Session};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct Envelope {
    pub scene: Value,
    pub plan: Value,
    pub report: Value,
    pub blocks: Vec<[V; 2]>,
    pub model: Vec<u8>,
}

/// The rest bounds include both native vertices and their Packed representation.
pub fn native(
    source: &Snapshot,
    plan: Value,
    cell: f64,
    margin: f64,
    parts: Option<Vec<String>>,
) -> Result<Envelope, String> {
    build(
        Targets::Native(source),
        route::native_bounds(source)?,
        plan,
        cell,
        margin,
        parts,
    )
}

pub fn imported(
    source: &Imported,
    plan: Value,
    cell: f64,
    margin: f64,
    parts: Option<Vec<String>>,
) -> Result<Envelope, String> {
    let (targets, boxes) = route::imported_bounds(source)?;
    build(targets, boxes, plan, cell, margin, parts)
}

fn build(
    targets: Targets<'_>,
    boxes: BTreeMap<String, Bounds>,
    spec: Value,
    cell: f64,
    margin: f64,
    parts: Option<Vec<String>>,
) -> Result<Envelope, String> {
    if !(cell > 0. && cell <= 1e9 && (0.0..=1e9).contains(&margin)) {
        return Err("use a positive cell and nonnegative margin up to 1e9 metres".into());
    }
    let (plan, clip, rig) = editor::prepare(&targets, spec)?;
    let names = match parts {
        Some(list) if (1..=1024).contains(&list.len()) => select(&targets, &list)?,
        Some(_) => return Err("expected 1..1024 part selectors".into()),
        None => rig.owners.keys().cloned().collect(),
    };
    let mut grid = grid::Grid::new(cell);
    let mut stats = sweep::Stats::default();
    for name in &names {
        let &owner = rig
            .owners
            .get(name)
            .ok_or_else(|| format!("{name:?} is not assigned to a joint"))?;
        let b = *boxes.get(name).ok_or("missing motion envelope geometry")?;
        stats.sweep(&mut grid, &clip, &rig, (owner, b), margin)?;
    }
    let (cells, merged) = merge::union(grid.rows)?;
    let blocks: Vec<_> = merged.into_iter().map(|b| merge::metres(b, cell)).collect();
    let mut overall = Bounds {
        lo: blocks[0][0],
        hi: blocks[0][1],
    };
    let mut geometry = Vec::new();
    for (i, &[lo, hi]) in blocks.iter().enumerate() {
        overall.include(lo);
        overall.include(hi);
        let center = scale(add(lo, hi), 0.5);
        geometry.push(
            json!({"name":format!("Keep-out {:03}",i+1),"color":"#F29B42",
            "shape":{"type":"box","center":center,"size":sub(hi,lo)}}),
        );
    }
    let scene = json!({"name":"Motion envelope","version":1,"parts":geometry});
    // Validate the editable output through the same path an agent uses to reload it.
    let mut session = Session::default();
    session.load(serde_json::from_value(scene.clone()).map_err(|e| format!("envelope: {e}"))?)?;
    let model = glb::standard(&session.meshes())?;
    let report = json!({
        "method":"swept_part_boxes","units":"metres","cell":cell,"margin":margin,
        "parts":names,"cells":cells,"boxes":blocks.len(),"volume":cells as f64*cell.powi(3),
        "min":overall.lo,"max":overall.hi,"samples":rig.times.len(),
        "partIntervals":stats.intervals,"maxGuard":stats.guard,"maxChordError":stats.deviation,
        "scope":"Conservative layout estimate over the whole clip. Plan checks and collisions are not evaluated."
    });
    Ok(Envelope {
        scene,
        plan,
        report,
        blocks,
        model,
    })
}
