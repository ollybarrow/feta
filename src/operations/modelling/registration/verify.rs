//! Check independent world-space samples against both versions of the candidate.
use super::{Fault, Session, Value, V};
use crate::{
    inspect::import,
    operations::{delivery, surface_error::measure},
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Checkpoint {
    name: String,
    points: Vec<V>,
}

fn normalize(
    checkpoints: &mut [Checkpoint],
    selected: &[String],
    factor: f64,
) -> Result<(), Fault> {
    if checkpoints.len() > 16 {
        return Err("expected at most 16 checkpoint groups".into());
    }
    let mut names = HashSet::new();
    let mut total = 0;
    for group in checkpoints {
        if !selected.contains(&group.name) {
            return Err(format!("checkpoint part {:?} is not selected", group.name).into());
        }
        if !names.insert(&group.name) {
            return Err(format!("duplicate checkpoint part {:?}", group.name).into());
        }
        total += group.points.len();
        if group.points.is_empty() || total > 4096 {
            return Err("supply nonempty checkpoint groups with at most 4096 points total".into());
        }
        for coordinate in group.points.iter_mut().flatten() {
            let metres = *coordinate * factor;
            if !(-1e9..=1e9).contains(coordinate)
                || !(-1e9..=1e9).contains(&metres)
                || (*coordinate != 0. && metres == 0.)
            {
                return Err(format!("invalid checkpoint coordinate for {:?}", group.name).into());
            }
            *coordinate = metres;
        }
    }
    Ok(())
}

pub(super) fn verify(
    candidate: &Session,
    selected: &[String],
    mut checkpoints: Vec<Checkpoint>,
    factor: f64,
    tolerance: f64,
) -> Result<Vec<Value>, Fault> {
    if checkpoints.is_empty() {
        return Ok(Vec::new());
    }
    normalize(&mut checkpoints, selected, factor)?;
    // Keep all parts together so the decoder sees the same geometry as an export.
    let meshes = candidate.meshes();
    let decoded = import::glb(&delivery::model(candidate, &Value::Null, false)?)?.meshes;
    let mut reports = Vec::with_capacity(checkpoints.len());
    for Checkpoint { name, points } in checkpoints {
        let source = meshes
            .iter()
            .find(|mesh| mesh.name == name)
            .ok_or_else(|| format!("unknown checkpoint part {name:?}"))?;
        let delivered = decoded
            .iter()
            .find(|mesh| mesh.name == name)
            .ok_or_else(|| format!("Packed GLB has no part {name:?}"))?;
        let native = measure(source, &points, tolerance)?;
        let packed = measure(delivered, &points, tolerance)?;
        let pass = native["pass"] == true && packed["pass"] == true;
        reports.push(json!({
            "name":name, "pointCount":points.len(), "pass":pass,
            "native":native, "packed":packed
        }));
    }
    Ok(reports)
}
