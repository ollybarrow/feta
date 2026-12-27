//! Opt-in slice-based build poses. The existing flat-contact policy stays
//! separate because a section above the plate cannot establish adhesion.
use super::{directions, footprint, section, Mesh, Pose, Settings, Value, V};
use crate::model::math::{scale, sub};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FirstLayer {
    height_mm: f64,
    min_area_mm2: f64,
    min_margin_mm: f64,
}

impl FirstLayer {
    pub(crate) fn parse(value: &Value) -> Result<Self, String> {
        if !value.is_object() {
            return Err("firstLayer requires a height, area and balance margin".into());
        }
        let layer: Self = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        if !(0.001..=5.).contains(&layer.height_mm)
            || !(0.0001..=25_000_000.).contains(&layer.min_area_mm2)
            || !(0.0..=2500.).contains(&layer.min_margin_mm)
        {
            return Err("firstLayer limits outside supported range".into());
        }
        Ok(layer)
    }

    fn check(self, points: &[V], indices: &[u32]) -> Option<section::Section> {
        section::measure(points, indices, self.height_mm * 0.5)
            .filter(|s| s.area >= self.min_area_mm2 && s.margin >= self.min_margin_mm)
    }

    pub(super) fn poses(self, mesh: &Mesh, opts: &Settings, tol: f64) -> Result<Vec<Pose>, String> {
        // Keep the per-direction work proportional to the triangle count,
        // even when the mesh references only a small part of its vertex buffer.
        let mut points = vec![];
        let mut remap = vec![u32::MAX; mesh.positions.len()];
        let mut indices = Vec::with_capacity(mesh.indices.len());
        for &i in &mesh.indices {
            let index = &mut remap[i as usize];
            if *index == u32::MAX {
                *index = points.len() as u32;
                points.push(scale(mesh.positions[i as usize].map(f64::from), 1000.));
            }
            indices.push(*index);
        }
        let choices = directions::rank(&indices, &points, self.height_mm, opts.bed_mm[2] + tol);
        for d in choices {
            let frame = footprint::frame(d.up);
            let rotated: Vec<_> = points
                .iter()
                .map(|&p| {
                    let mut q = footprint::rotate(frame, p);
                    q[2] -= d.bed;
                    q
                })
                .collect();
            if self.check(&rotated, &indices).is_some() {
                let poses = footprint::fit(&rotated, &d, opts, tol);
                if !poses.is_empty() {
                    return Ok(poses);
                }
            }
        }
        Err(format!("{:?}: no sampled build pose fits the bed and firstLayer limits ({} mm², {} mm balance margin)",mesh.name,self.min_area_mm2,self.min_margin_mm))
    }

    // Recompute on the actual decoded 3MF, after both rotations, packing
    // and serialization. A threshold lost to coordinate rounding fails.
    pub(crate) fn verify(self, mesh: &Mesh, placement: &mut Value) -> Result<(), String> {
        let points: Vec<_> = mesh
            .positions
            .iter()
            .map(|&[x, y, z]| scale([x, -z, y].map(f64::from), 1000.))
            .collect();
        let cut = self
            .check(&points, &mesh.indices)
            .ok_or_else(|| format!("3MF for {:?} fails firstLayer checks", mesh.name))?;
        let layer = &mut placement["first_layer"];
        layer["height_mm"] = json!(self.height_mm);
        layer["area_mm2"] = json!(cut.area);
        layer["margin_mm"] = json!(cut.margin);
        Ok(())
    }
}

impl Pose {
    pub(super) fn rotate(self, v: [f32; 3]) -> V {
        let p = v.map(f64::from);
        match self.frame {
            Some(basis) => footprint::rotate(basis, p),
            None => super::orientation::rotate(p, self.up, self.turn),
        }
    }
    pub(super) fn record(self, at: V, placement: &mut Value) {
        if let Some(rotation) = self.frame {
            placement["first_layer"] = json!({"rotation":rotation,
                "translation_mm":sub(at,scale(self.min,1000.))});
        }
    }
}
