//! Native bores and candidate cylindrical walls in triangulated parts.
//! Oppositely wound rings distinguish a hollow wall from an outer cylinder.
use crate::model::{
    math::{add, scale, unit, V},
    Mesh, Shape,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Hole {
    pub center_m: V,
    axis: V,
    diameter_m: f64,
    evidence: &'static str,
}

pub(super) fn find(shape: &Shape, mesh: &Mesh, budget: &mut usize) -> Option<Vec<Hole>> {
    let mut holes = Vec::new();
    match shape {
        Shape::ProfileExtrusion(spec) => {
            for (center_m, axis, diameter_m) in spec.bores() {
                holes.push(Hole {
                    center_m,
                    axis,
                    diameter_m,
                    evidence: "circular through hole in extrusion profile",
                });
            }
        }
        Shape::Lathe(spec) if spec.closed => {
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut radius = f64::INFINITY;
            for &[z, r] in &spec.profile {
                min = min.min(z);
                max = max.max(z);
                radius = radius.min(r);
            }
            let axis = unit(spec.axis)?;
            holes.push(Hole {
                center_m: add(spec.origin, scale(axis, (min + max) / 2.)),
                diameter_m: 2. * radius,
                axis,
                evidence: "closed annular lathe profile",
            });
        }
        Shape::Mesh(_) | Shape::MeshBuffer(_) | Shape::RadialPattern(_) => {
            *budget = budget.checked_sub(mesh.indices.len() / 3)?;
            for axis in 0..3 {
                scan(mesh, axis, &mut holes);
            }
        }
        _ => {}
    }
    Some(holes)
}

// A rim point in projected UV and the wall's low and high stations.
// Weld exactly coincident positions, even across duplicated normal seams.
type Key = [u32; 4];

fn scan(mesh: &Mesh, k: usize, holes: &mut Vec<Hole>) {
    let u = (k + 1) % 3;
    let v = (k + 2) % 3;
    let mut edges = BTreeMap::<(Key, Key), u8>::new();
    for face in mesh.indices.as_chunks::<3>().0 {
        let p = face.map(|i| mesh.positions[i as usize]);
        for i in 0..3 {
            let (a, b, c) = (p[i], p[(i + 1) % 3], p[(i + 2) % 3]);
            if a[k] != b[k] || c[k] == a[k] {
                continue;
            }
            // One side of this triangle must be exactly axial.
            if ![a, b].iter().any(|x| x[u] == c[u] && x[v] == c[v]) {
                continue;
            }
            let key = |x: [f32; 3]| {
                [x[u], x[v], a[k].min(c[k]), a[k].max(c[k])].map(|n| {
                    if n == 0. {
                        0
                    } else {
                        n.to_bits()
                    }
                })
            };
            if a[k] < c[k] {
                *edges.entry((key(a), key(b))).or_default() |= 1;
            } else {
                *edges.entry((key(b), key(a))).or_default() |= 2;
            }
        }
    }
    let mut next = BTreeMap::new();
    for ((a, b), mask) in edges {
        if mask == 3 {
            // Reject branching paths instead of guessing an edge.
            next.entry(a).and_modify(|n| *n = None).or_insert(Some(b));
        }
    }
    while let Some((&start, _)) = next.first_key_value() {
        let mut ring = Vec::new();
        let mut cursor = start;
        while let Some(Some(to)) = next.remove(&cursor) {
            ring.push(cursor.map(|x| f64::from(f32::from_bits(x))));
            cursor = to;
            if cursor == start {
                if let Some(hole) = fit(&ring, k) {
                    holes.push(hole);
                }
                break;
            }
        }
    }
}

fn fit(ring: &[[f64; 4]], k: usize) -> Option<Hole> {
    if ring.len() < 8 {
        return None;
    }
    let mean = |i: usize| ring.iter().map(|p| p[i]).sum::<f64>() / ring.len() as f64;
    let (x, y) = (mean(0), mean(1));
    let radius = |p: &[f64; 4]| (p[0] - x).hypot(p[1] - y);
    let r = ring.iter().map(radius).sum::<f64>() / ring.len() as f64;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let area = (a[0] - x) * (b[1] - y) - (a[1] - y) * (b[0] - x);
        if area >= 0. || (radius(a) - r).abs() > 0.01 * r {
            return None;
        }
    }
    let mut center_m = [0.; 3];
    center_m[k] = (ring[0][2] + ring[0][3]) / 2.;
    center_m[(k + 1) % 3] = x;
    center_m[(k + 2) % 3] = y;
    let mut axis = [0.; 3];
    axis[k] = 1.;
    Some(Hole {
        center_m,
        axis,
        diameter_m: 2. * r,
        evidence: "inferred inward cylindrical wall",
    })
}

#[test]
fn extruded_bore_preserves_design_coordinates_across_units_and_edits() {
    let mut part: crate::model::Part = serde_json::from_value(serde_json::json!({
        "name":"panel", "unit":"mm",
        "shape":{"type":"profile_extrusion","plane":"xz","origin":[10,20,30],
            "profile":{"type":"rectangle","size":[20,20],"radius":2},
            "distance":-6,"tolerance":0.01,
            "holes":[{"type":"circle","center":[4,-2],"radius":1.5},
                     {"type":"slot","center":[-4,2],"length":4,"width":2,"angle_deg":30}]}
    }))
    .unwrap();
    crate::semantic::Transform {
        pivot: [0.01, 0.02, 0.03],
        scale: 2.,
        offset: [0.1, 0., 0.2],
    }
    .apply(&mut part.shape);
    let mesh = crate::model::generate(&part).unwrap();
    let holes = find(&part.shape, &mesh, &mut 0).unwrap();
    assert_eq!(holes.len(), 1);
    let bore = &holes[0];
    for (actual, expected) in bore.center_m.into_iter().zip([0.118, 0.014, 0.226]) {
        assert!((actual - expected).abs() < 1e-12);
    }
    assert_eq!(bore.axis.map(f64::abs), [0., 1., 0.]);
    assert!((bore.diameter_m - 0.006).abs() < 1e-12);
}
