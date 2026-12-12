//! Detect a set of congruent, disconnected islands distributed on a circle.
//! A full regenerated surface test decides whether one seed really suffices.
mod average;
use super::basic::Bounds;
use crate::{
    mechanics::rolling::axes,
    model::{math::*, Indexed, Mesh, Pattern, Shape},
};
use std::collections::HashMap;

fn root(ids: &mut [usize], mut i: usize) -> usize {
    while i != ids[i] {
        ids[i] = ids[ids[i]];
        i = ids[i];
    }
    i
}

fn islands(m: &Mesh) -> Option<Vec<Vec<u32>>> {
    if m.indices.len() < 27 {
        return None;
    }
    let mut weld = HashMap::new();
    let mut ids: Vec<_> = m
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
            *weld.entry(key).or_insert(i)
        })
        .collect();
    for tri in m.indices.chunks_exact(3) {
        let a = root(&mut ids, tri[0] as usize);
        for &i in &tri[1..] {
            let b = root(&mut ids, i as usize);
            ids[b] = a;
        }
    }
    let mut index = HashMap::new();
    let mut pieces = Vec::new();
    for &v in &m.indices {
        let k = root(&mut ids, v as usize);
        let id = *index.entry(k).or_insert_with(|| {
            pieces.push(Vec::new());
            pieces.len() - 1
        });
        if pieces.len() > 256 {
            return None;
        }
        pieces[id].push(v);
    }
    if pieces.len() < 3 || pieces.iter().any(|p| p.len() != pieces[0].len()) {
        return None;
    }
    Some(pieces)
}

fn seed(m: &Mesh, indices: &[u32]) -> Mesh {
    let mut piece = Mesh::default();
    let mut ids = HashMap::new();
    for &i in indices {
        let v = *ids.entry(i).or_insert_with(|| {
            piece.positions.push(m.positions[i as usize]);
            piece.normals.push(m.normals[i as usize]);
            piece.positions.len() as u32 - 1
        });
        piece.indices.push(v);
    }
    piece
}

pub(super) fn fit(m: &Mesh, limit: f64) -> Option<Shape> {
    let pieces = islands(m)?;
    let count = pieces.len();
    let centers: Vec<_> = pieces
        .iter()
        .map(|ids| {
            let sum = ids.iter().fold([0.; 3], |s, &i| {
                add(s, m.positions[i as usize].map(f64::from))
            });
            scale(sum, 1. / ids.len() as f64)
        })
        .collect();
    let origin = scale(
        centers.iter().copied().fold([0.; 3], add),
        1. / count as f64,
    );
    let normals: Vec<_> = centers.iter().map(|v| v.map(|x| x as f32)).collect();
    let axis = axes(&normals)[2];
    let a = sub(centers[0], origin);
    let r = dot(a, a).sqrt();
    if r <= limit {
        return None;
    }
    let x = unit(a)?;
    let y = cross(axis, x);
    let mut slots = vec![false; count];
    let mut order = vec![];
    let step = std::f64::consts::TAU / count as f64;
    for c in centers {
        let d = sub(c, origin);
        let j = (dot(y, d).atan2(dot(x, d)) / step)
            .round()
            .rem_euclid(count as f64) as usize;
        let (s, c) = (j as f64 * step).sin_cos();
        let e = sub(d, add(scale(x, r * c), scale(y, r * s)));
        if dot(e, e) > limit.powi(2) || slots[j] {
            return None;
        }
        slots[j] = true;
        order.push(j);
    }
    let mut child = seed(m, &pieces[0]);
    average::refine(&mut child, m, &pieces, origin, axis, step, &order);
    let bounds = Bounds::new(&child);
    let shape = super::primitive(&child, bounds, limit)
        .map(|v| v.0)
        .unwrap_or_else(|| {
            Shape::Mesh(Indexed {
                positions: child.positions.iter().map(|v| v.map(f64::from)).collect(),
                normals: Some(child.normals.iter().map(|v| v.map(f64::from)).collect()),
                indices: child.indices,
                texcoords: None,
                colors: None,
            })
        });
    Some(Shape::RadialPattern(Pattern {
        origin,
        axis,
        count,
        shape: Box::new(shape),
    }))
}
