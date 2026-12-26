//! Cut both bearing surfaces into the original extrusions. Keep the seed
//! profiles in the recipe, as with other blind cuts on a native panel.
use super::{super::mesh, projection, stock::Recess, Part, Pattern, Result, Shape, Value, V};
use crate::{
    collision::Collider,
    model::{Mesh, Pocket},
    operations::spatial,
};
use serde_json::json;
use std::f64::consts::{PI, TAU};

const EPS: f64 = 0.000005; // 0.005 mm, same as the hardware seat checks

impl Recess {
    fn apothem(&self, p: &Pattern, side: usize) -> f64 {
        // Allow 2 microns for f32 vertices. Size the inscribed opening, so
        // the head also clears the middle of each tessellated chord.
        let bearing = [p.head, p.corner * 3_f64.sqrt() / 2.][side];
        bearing + self.gap + 0.000002
    }

    pub(super) fn cut(&self, p: &Pattern, part: &mut Part, side: usize) -> Result<()> {
        let Shape::ProfileExtrusion(spec) = &part.shape else {
            return Err("recess requires the original drilled panels".into());
        };
        let [u, v, k] = p.plane.axes();
        let count = [96, 6][side];
        let apothem = self.apothem(p, side);
        if side == 1 && apothem + EPS >= p.corner {
            return Err("nut trap clearance allows the hex nut to turn".into());
        }
        let radius = apothem / (PI / count as f64).cos();
        let end = (spec.distance.signum() == p.axis[k]) == (side == 1);
        let mut cuts = Vec::new();
        for &seat in &p.seats {
            let ring = (0..count)
                .map(|i| {
                    let (s, c) = (TAU * i as f64 / count as f64).sin_cos();
                    [seat[u] + radius * c, seat[v] + radius * s]
                })
                .collect();
            let floor = seat[k] + p.axis[k] * [0., p.grip][side];
            cuts.push(Pocket { ring, floor, end });
        }
        let (raw, _) = spec.pocketed(&mut cuts)?;
        // pocketed rejects intersecting rims, but permits unrelated holes
        // wholly inside a cut. Only shorten the matched circular bore.
        let rings = spec.rings()?;
        for cut in &cuts {
            if rings[1..].iter().filter(|r| cut.covers(r[0])).count() != 1 {
                return Err("recess would also shorten a neighbouring opening".into());
            }
        }
        part.shape = mesh::indexed(&raw);
        part.material
            .get_or_insert_with(Default::default)
            .keep_positions = true;
        Ok(())
    }

    pub(super) fn report(&self, p: &Pattern, gap: f64) -> Value {
        json!({
            "headDepthMm":self.depth[0]*1000., "nutDepthMm":self.depth[1]*1000.,
            "headFloorMm":self.floor[0]*1000., "nutFloorMm":self.floor[1]*1000.,
            "headSetbackMm":(self.depth[0]-p.height)*1000.,
            "tipSetbackMm":(self.depth[1]+p.grip-p.length)*1000.,
            "headPocketDiameterMm":self.apothem(p,0)*2000.,
            "nutPocketAcrossFlatsMm":self.apothem(p,1)*2000.,
            "minClearanceMm":gap
        })
    }

    pub(super) fn verify(
        &self,
        p: &Pattern,
        seat: V,
        panels: [&Mesh; 2],
        hardware: [&Mesh; 2],
    ) -> Result<f64> {
        let axes = p.plane.axes();
        let k = axes[2];
        let station = |mesh: &Mesh, high: bool| {
            let sign = if high { 1. } else { -1. };
            sign * mesh
                .indices
                .iter()
                .map(|&i| sign * p.axis[k] * (f64::from(mesh.positions[i as usize][k]) - seat[k]))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let front = station(panels[0], false);
        let rear = station(panels[1], true);
        let tip = station(hardware[0], true);
        if station(hardware[0], false) - front + EPS < self.setback
            || rear - tip + EPS < self.setback
            || (station(panels[0], true) - self.floor[0]).abs() > EPS
            || (p.grip - station(panels[1], false) - self.floor[1]).abs() > EPS
        {
            return Err("recess misses the requested floor or exterior setback".into());
        }
        let mut gap = f64::INFINITY;
        for (side, panel) in panels.into_iter().enumerate() {
            let mid = seat[k] + p.axis[k] * [front, rear + p.grip][side] / 2.;
            let radius = projection::slab_radius(panel, seat, axes, [mid, mid]);
            if (radius - self.apothem(p, side)).abs() > EPS {
                return Err("incorrect counterbore or nut trap opening".into());
            }
            let insert = Collider::new(hardware[side]);
            if distance(panel, &insert)? > EPS {
                return Err("hardware does not contact its bearing floor".into());
            }
            // Only the pocket walls span the middle of the recess at this
            // bore. Exclude the bearing floor and the smaller through bore.
            let z = |i: u32| f64::from(panel.positions[i as usize][k]);
            let walls = Mesh {
                positions: panel.positions.clone(),
                indices: panel
                    .indices
                    .chunks_exact(3)
                    .filter(|t| t.iter().any(|&i| z(i) < mid) && t.iter().any(|&i| z(i) > mid))
                    .flatten()
                    .copied()
                    .collect(),
                ..Mesh::default()
            };
            gap = gap.min(distance(&walls, &insert)?);
        }
        if gap < self.gap {
            return Err("insufficient recess side clearance".into());
        }
        Ok(gap * 1000.)
    }
}

fn distance(panel: &Mesh, insert: &Collider) -> Result<f64> {
    let surface = Collider::new(panel);
    let hit = surface
        .posed(std::convert::identity)
        .closest(&insert.posed(std::convert::identity), f64::INFINITY)
        .ok_or("cannot measure recessed hardware clearance")?;
    Ok(hit.distance)
}

pub(super) fn solid(panel: &Mesh) -> Result<()> {
    let stats = spatial::inspect(panel);
    if stats["watertight"] != true
        || stats["topology"]["components"] != 1
        || stats["volumeM3"].as_f64().is_none_or(|v| v <= 0.)
    {
        return Err("recess must leave one closed, oriented panel".into());
    }
    Ok(())
}
