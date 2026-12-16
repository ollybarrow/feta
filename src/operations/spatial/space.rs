use super::{arg, bounds, Bounds, Fault, Geometry, Mesh, V};
use crate::{
    collision::Collider,
    model::{
        math::{add, cross, dot, scale, sub, unit},
        Sets,
    },
};
use serde_json::{json, Value};
use std::collections::HashSet;

// The BVH rejects most triangle pairs in practice. This upper bound also
// constrains the worst case of coincident bounding boxes in dense scenes.
pub(super) const MAX_PAIR_TESTS: usize = 256_000_000;

struct Surface<'a> {
    mesh: &'a Mesh,
    probes: Vec<V>,
    solid: bool,
    bounds: Bounds,
}

impl<'a> Surface<'a> {
    fn new(mesh: &'a Mesh) -> Self {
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

    fn encloses(&self, other: &Surface, budget: &mut usize) -> Result<bool, Fault> {
        if !self.solid {
            return Ok(false);
        }
        for &probe in &other.probes {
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
                && (a.encloses(b, &mut winding_budget)? || b.encloses(a, &mut winding_budget)?)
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

/// A feasible placement can slide towards -X and then -Y until it touches
/// a wall or obstacle. Try those breakpoints and sweep the blocked Z ranges.
pub(super) fn place(meshes: &[&Mesh], args: &Value, clearance: f64) -> Result<Value, Fault> {
    let min: V = arg(args, "min")?;
    let max: V = arg(args, "max")?;
    let size: V = arg(args, "size")?;
    for i in 0..3 {
        if min[i] >= max[i]
            || min[i] < -1e9
            || max[i] > 1e9
            || size[i] <= 0.
            || size[i] > 1e9
            || min[i] + size[i] == min[i]
            || max[i] - size[i] == max[i]
        {
            return Err(
                "use min < max, positive representable size and coordinates within ±1e9 m".into(),
            );
        }
    }
    let lo = add(min, [clearance; 3]);
    let hi = sub(max, [clearance; 3]);
    let obstacles: Vec<_> = meshes.iter().map(|m| bounds(m)).collect();
    let mut padded: Vec<_> = obstacles
        .iter()
        .map(|b| Bounds {
            low: sub(b.low, [clearance; 3]),
            high: add(b.high, [clearance; 3]),
        })
        .filter(|b| (0..3).all(|i| b.high[i] > lo[i] && b.low[i] < hi[i]))
        .collect();
    padded.sort_by(|a, b| a.low[2].total_cmp(&b.low[2]));
    let starts = |axis: usize| {
        let mut v = vec![lo[axis]];
        v.extend(padded.iter().map(|b| b.high[axis]));
        v.retain(|&x| x + size[axis] <= hi[axis]);
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let xs = starts(0);
    let ys = starts(1);
    let mut report = json!({"method":"axis_aligned_bounds","units":"m","found":false,"size":size,"clearance":clearance});
    for x in xs {
        let row: Vec<_> = padded
            .iter()
            .filter(|b| b.low[0] < x + size[0] && b.high[0] > x)
            .collect();
        for &y in &ys {
            let mut z = lo[2];
            for b in &row {
                if b.low[2] >= z + size[2] {
                    break;
                }
                if b.low[1] < y + size[1] && b.high[1] > y {
                    z = z.max(b.high[2]);
                }
            }
            if z + size[2] <= hi[2] {
                let low = [x, y, z];
                let high = add(low, size);
                report["found"] = json!(true);
                report["bounds"] = json!([low, high]);
                report["center"] = json!(scale(add(low, high), 0.5));
                return Ok(report);
            }
        }
    }
    Ok(report)
}
