use super::{bounds, Bounds, Fault, Geometry, Mesh, V};
use crate::{
    collision::Collider,
    model::{
        math::{cross, dot, sub, unit},
        Sets,
    },
};
use serde_json::{json, Value};
use std::collections::HashSet;

// The BVH rejects most triangle pairs in practice. This upper bound also
// constrains the worst case of coincident bounding boxes in dense scenes.
pub(super) const MAX_PAIR_TESTS: usize = 256_000_000;

pub(in crate::operations) struct Surface<'a> {
    pub(in crate::operations) mesh: &'a Mesh,
    probes: Vec<V>,
    pub(in crate::operations) solid: bool,
    pub(in crate::operations) bounds: Bounds,
}

impl<'a> Surface<'a> {
    pub(in crate::operations) fn new(mesh: &'a Mesh) -> Self {
        let geo = Geometry::new(mesh);
        let stats = geo.analyze().stats;
        let mut sets = Sets::new(geo.points.len());
        for &[a, b, c] in &geo.faces {
            sets.join(a, b);
            sets.join(a, c);
        }
        // If disjoint surfaces never cross, one sample per connected island
        // is sufficient. A single part can contain several separate bodies.
        let mut seen = HashSet::new();
        let probes = geo
            .faces
            .iter()
            .filter_map(|&[i, _, _]| seen.insert(sets.root(i)).then_some(geo.points[i as usize]))
            .collect();
        let solid =
            stats.watertight() && stats.inconsistent_edges == 0 && stats.zero_volume_shells == 0;
        Self {
            mesh,
            probes,
            solid,
            bounds: bounds(mesh),
        }
    }

    // Offset of the other surface relative to this one, in metres.
    pub(in crate::operations) fn encloses(
        &self,
        other: &Surface,
        offset: V,
        budget: &mut usize,
    ) -> Result<bool, Fault> {
        if !self.solid {
            return Ok(false);
        }
        for &point in &other.probes {
            let probe = super::add(point, offset);
            if !(0..3).all(|i| self.bounds.low[i] < probe[i] && probe[i] < self.bounds.high[i]) {
                continue;
            }
            *budget = budget
                .checked_sub(self.mesh.indices.len() / 3)
                .ok_or("too many containment tests. Select fewer or simpler parts")?;
            // Sum oriented solid angles. An oppositely wound cavity cancels
            // its outer shell. A consistently reversed solid is also valid.
            let mut sum = 0.;
            for tri in self.mesh.indices.as_chunks::<3>().0 {
                let [Some(a), Some(b), Some(c)] =
                    tri.map(|i| unit(sub(self.mesh.positions[i as usize].map(f64::from), probe)))
                else {
                    return Err("ambiguous containment at a coincident mesh point".into());
                };
                sum += 2. * dot(a, cross(b, c)).atan2(1. + dot(a, b) + dot(b, c) + dot(c, a));
            }
            if sum.abs() > std::f64::consts::TAU {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(in crate::operations) fn interference(
    meshes: &[&Mesh],
    clearance: f64,
    limit: usize,
) -> Result<Value, Fault> {
    if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 2_000_000 {
        return Err("interference inspection supports up to 2000000 triangles".into());
    }
    let surfaces: Vec<_> = meshes.iter().map(|m| Surface::new(m)).collect();
    let surface_only: Vec<_> = surfaces
        .iter()
        .filter(|s| !s.solid)
        .map(|s| &s.mesh.name)
        .collect();
    let shapes: Vec<_> = meshes.iter().map(|m| Collider::new(m)).collect();
    let posed: Vec<_> = shapes
        .iter()
        .map(|s| s.posed(std::convert::identity))
        .collect();
    let mut remaining = MAX_PAIR_TESTS;
    let mut winding_budget = 8_000_000usize;
    let mut count = 0;
    let mut hits = vec![];
    for (i, a) in surfaces.iter().enumerate() {
        for (j, b) in surfaces.iter().enumerate().skip(i + 1) {
            let gap = a.bounds.gap2(&b.bounds);
            if gap > clearance * clearance {
                continue;
            }
            let price = (a.mesh.indices.len() / 3).saturating_mul(b.mesh.indices.len() / 3);
            remaining=remaining.checked_sub(price)
                .ok_or("interference comparison budget exceeded. Select fewer parts or simplify the meshes")?;
            let threshold = if gap == 0. { f64::INFINITY } else { clearance };
            let Some(hit) = posed[i].closest(&posed[j], threshold) else {
                continue;
            };
            let kind = if hit.distance == 0. {
                "contact_or_crossing"
            } else if gap == 0.
                && (a.encloses(b, [0.; 3], &mut winding_budget)?
                    || b.encloses(a, [0.; 3], &mut winding_budget)?)
            {
                "containment"
            } else if hit.distance <= clearance {
                "within_clearance"
            } else {
                continue;
            };
            count += 1;
            if hits.len() < limit {
                hits.push(json!({"a":a.mesh.name,"b":b.mesh.name,"kind":kind,
                    "distance":hit.distance,"points":[hit.a,hit.b]}));
            }
        }
    }
    Ok(
        json!({"units":"m","count":count,"hits":hits,"truncated":count>hits.len(),"surfaceOnly":surface_only}),
    )
}
