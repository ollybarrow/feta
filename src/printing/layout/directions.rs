//! Predict support demand and rank possible build directions before slicing.
mod balance;
use super::V;
use crate::model::math::{add, cross, dot, scale, sub, unit};
use std::collections::BTreeSet;

pub(super) struct Direction {
    pub up: V,
    pub bed: f64,
    pub height: f64,
    pub contact: f64,
    pub overhang: f64,
    pub cost: f64,
}

struct Face {
    area: V,
    length: f64,
    center: V,
}

const AXES: [V; 6] = [
    [0., 1., 0.],
    [0., -1., 0.],
    [1., 0., 0.],
    [-1., 0., 0.],
    [0., 0., 1.],
    [0., 0., -1.],
];

// Use both large faces and distributed samples. Many small facets can
// describe a better base on a curved part than any single broad face.
fn candidates(faces: &[Face]) -> Vec<V> {
    let mut normals = AXES.to_vec();
    let mut ranked: Vec<_> = faces.iter().collect();
    ranked.sort_by(|a, b| b.length.total_cmp(&a.length));
    let mut seen = BTreeSet::new();
    let mut samples = vec![];
    for f in ranked {
        let Some(n) = unit(scale(f.area, -1.)) else {
            continue;
        };
        let key = n.map(|x| (x * 1e5).round() as i32);
        if seen.insert(key) {
            samples.push(n);
        }
    }
    let half = (500_000 / faces.len()).clamp(8, 128);
    if samples.len() <= 2 * half {
        normals.extend(samples);
    } else {
        normals.extend_from_slice(&samples[..half]);
        for i in 0..half {
            normals.push(samples[half + i * (samples.len() - half) / half]);
        }
    }
    normals
}

pub(super) fn rank<'a>(
    indices: &'a [u32],
    points: &'a [V],
    layer: f64,
    ceiling: f64,
) -> impl Iterator<Item = Direction> + 'a {
    let faces: Vec<_> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| points[i as usize]);
            let area = scale(cross(sub(b, a), sub(c, a)), 0.5);
            Face {
                area,
                length: dot(area, area).sqrt(),
                center: scale(add(add(a, b), c), 1. / 3.),
            }
        })
        .collect();
    // Preserve existing choices. Only search for multi-edge supports
    // after every sampled face normal failed the caller's first-layer checks.
    [false, true].into_iter().flat_map(move |fallback| {
        let normals = if fallback {
            balance::normals(points, indices)
        } else {
            candidates(&faces)
        };
        order(&faces, points, layer, ceiling, normals)
    })
}

fn order(
    faces: &[Face],
    points: &[V],
    layer: f64,
    ceiling: f64,
    normals: Vec<V>,
) -> Vec<Direction> {
    let mut choices = vec![];
    let limit = (45.000001_f64).to_radians().sin();
    for up in normals {
        let (mut bed, mut top) = (f64::INFINITY, f64::NEG_INFINITY);
        for &p in points {
            let h = dot(up, p);
            bed = bed.min(h);
            top = top.max(h);
        }
        let height = top - bed;
        if height > ceiling || height < layer {
            continue;
        }
        let mut d = Direction {
            up,
            bed,
            height,
            contact: 0.,
            overhang: 0.,
            cost: 0.,
        };
        for face in faces {
            let down = -dot(face.area, up);
            if down <= limit * face.length {
                continue;
            }
            let h = dot(face.center, up) - bed;
            if h <= 1e-10 {
                d.contact += down;
            } else {
                d.overhang += down;
                // This sums projected columns. Ignore the first slice and
                // keep the estimate separate from actual support material.
                d.cost += down * (h - layer * 0.5).max(0.);
            }
        }
        choices.push(d);
    }
    choices.sort_by(|a, b| {
        a.cost
            .total_cmp(&b.cost)
            .then(a.overhang.total_cmp(&b.overhang))
            .then(b.contact.total_cmp(&a.contact))
            .then(a.height.total_cmp(&b.height))
    });
    choices
}
