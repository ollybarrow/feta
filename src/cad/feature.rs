//! Resolved feature schema. Only normalized, typed inputs cross the CAD bridge.
mod schema;

use crate::model::valid_name;
use schema::{positive, Operation, Spec};
use serde_json::Value;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub(super) enum Kind {
    Sketch,
    Body,
}

#[derive(Debug)]
pub(super) struct Feature {
    pub data: Value,
    pub dependencies: Vec<(String, Kind)>,
    pub kind: Kind,
    pub passthrough: Option<String>,
}

impl Feature {
    // Suppressing a modifier preserves its target, including for booleans.
    fn target(&mut self, id: String) {
        self.dependencies.push((id.clone(), Kind::Body));
        self.passthrough = Some(id);
    }
}

pub(super) fn parse(value: Value) -> Result<Feature, String> {
    let spec: Spec = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if !valid_name(&spec.id) {
        return Err(format!("invalid feature id {:?}", spec.id));
    }
    let mut feature = Feature {
        data: serde_json::to_value(&spec).map_err(|e| e.to_string())?,
        dependencies: Vec::new(),
        kind: Kind::Body,
        passthrough: None,
    };
    match spec.operation {
        Operation::Sketch { profile, holes, .. } => {
            profile.validate()?;
            for (i, hole) in holes.iter().enumerate() {
                hole.validate().map_err(|e| format!("holes[{i}]: {e}"))?;
            }
            feature.kind = Kind::Sketch;
        }
        Operation::Extrude {
            sketch,
            distance_mm,
        } => {
            if !distance_mm.is_finite() || distance_mm == 0.0 {
                return Err("extrude distance_mm must be nonzero".into());
            }
            feature.dependencies.push((sketch, Kind::Sketch));
        }
        Operation::Revolve {
            sketch, angle_deg, ..
        } => {
            if !(angle_deg > 0.0 && angle_deg <= 360.0) {
                return Err("revolve angle_deg must be in (0, 360]".into());
            }
            feature.dependencies.push((sketch, Kind::Sketch));
        }
        Operation::Sweep {
            sketch,
            path_mm,
            bend_radius_mm,
        } => {
            if !(2..=128).contains(&path_mm.len())
                || path_mm
                    .iter()
                    .enumerate()
                    .any(|(i, p)| path_mm[..i].contains(p))
            {
                return Err("sweep path_mm needs 2 to 128 distinct 3D points".into());
            }
            if bend_radius_mm < 0.0 {
                return Err("sweep bend_radius_mm must be nonnegative".into());
            }
            feature.dependencies.push((sketch, Kind::Sketch));
        }
        Operation::Loft { sketches, .. } => {
            if !(2..=64).contains(&sketches.len())
                || sketches
                    .iter()
                    .enumerate()
                    .any(|(i, id)| sketches[..i].contains(id))
            {
                return Err("loft needs 2 to 64 distinct sketches".into());
            }
            feature
                .dependencies
                .extend(sketches.into_iter().map(|id| (id, Kind::Sketch)));
        }
        Operation::Box { size_mm, .. } => positive("size_mm", &size_mm)?,
        Operation::Cylinder {
            radius_mm,
            height_mm,
            ..
        } => {
            positive("radius_mm", &[radius_mm])?;
            positive("height_mm", &[height_mm])?;
        }
        Operation::LinearPattern {
            step_mm: [0.0, 0.0, 0.0],
            ..
        } => {
            return Err("linear_pattern step_mm must be a nonzero vector".into());
        }
        Operation::LinearPattern { target, count, .. }
        | Operation::CircularPattern { target, count, .. } => {
            if !(2..=128).contains(&count) {
                return Err("pattern count must be 2 to 128, including the original".into());
            }
            feature.target(target);
        }
        Operation::Union { target, tool }
        | Operation::Subtract { target, tool }
        | Operation::Intersect { target, tool } => {
            if target == tool {
                return Err("target and tool must be distinct".into());
            }
            feature.target(target);
            feature.dependencies.push((tool, Kind::Body));
        }
        Operation::Fillet {
            target, radius_mm, ..
        } => {
            positive("radius_mm", &[radius_mm])?;
            feature.target(target);
        }
        Operation::Chamfer {
            target,
            distance_mm,
            ..
        } => {
            positive("distance_mm", &[distance_mm])?;
            feature.target(target);
        }
        Operation::Hollow {
            target,
            opening,
            thickness_mm,
        } => {
            positive("thickness_mm", &[thickness_mm])?;
            if opening
                .as_deref()
                .is_some_and(|s| !matches!(s, "+x" | "-x" | "+y" | "-y" | "+z" | "-z"))
            {
                return Err("opening must be +x, -x, +y, -y, +z or -z".into());
            }
            feature.target(target);
        }
        Operation::Hole {
            target,
            diameter_mm,
            depth_mm,
            ..
        } => {
            positive("diameter_mm", &[diameter_mm])?;
            if let Some(depth) = depth_mm {
                positive("depth_mm", &[depth])?;
            }
            feature.target(target);
        }
    }
    for (id, _) in &feature.dependencies {
        if !valid_name(id) {
            return Err(format!("invalid feature reference {id:?}"));
        }
    }
    Ok(feature)
}

#[cfg(test)]
mod tests;
