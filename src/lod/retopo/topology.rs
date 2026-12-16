//! Edge contractions reference original attribute tuples. Never contract
//! across an open seam, invert faces or eliminate a disconnected component.
use super::{
    quadric::{cross, dot, sub, Point},
    Edge, Fan,
};
use crate::model::Mesh;
use std::collections::HashMap;

// A paired seam can contract only if both sides follow the same edge.
// Junctions with more than two copies and one example of each bounding
// plane are immutable, preserving supports and overall part dimensions.
pub(super) fn seams(mesh: &Mesh) -> Vec<usize> {
    let p = &mesh.positions;
    let mut seen = HashMap::new();
    let mut mate: Vec<usize> = (0..p.len()).collect();
    for (i, v) in p.iter().enumerate() {
        if let Some(&j) = seen.get(&v.map(|x| (x + 0.).to_bits())) {
            let prev: usize = mate[j];
            if prev == j {
                mate[i] = j;
                mate[j] = i;
            } else {
                if prev != usize::MAX {
                    mate[prev] = usize::MAX;
                }
                mate[i] = usize::MAX;
                mate[j] = usize::MAX;
            }
        } else {
            seen.insert(v.map(|x| (x + 0.).to_bits()), i);
        }
    }
    for k in 0..3 {
        for sign in [1., -1.] {
            let i = (0..p.len())
                .min_by(|&a, &b| (p[a][k] * sign).total_cmp(&(p[b][k] * sign)))
                .unwrap();
            if mate[i] != usize::MAX {
                let j = mate[i];
                mate[j] = usize::MAX;
                mate[i] = usize::MAX;
            }
        }
    }
    mate
}

fn uv(m: &Mesh, i: usize, j: usize, k: usize) -> f64 {
    let [a, b, c] = [i, j, k].map(|id| m.texcoords[id].map(f64::from));
    (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
}

pub(super) fn allowed(m: &Mesh, p: &[Point], fan: &[Fan], i: usize, j: usize, outer: bool) -> bool {
    let a = &fan[i];
    let b = &fan[j];
    if b.is_empty() || b.len() > 64 {
        return false;
    }
    let removed = a.iter().filter(|v| v.0 == j || v.1 == j).count();
    if removed != if outer { 1 } else { 2 } || a.len() + b.len() <= 2 * removed {
        return false;
    }
    // Link condition. Only vertices opposite the disappearing edge may
    // belong to both fans. A shared link edge would fold a tetrahedron.
    for &Edge(x, y) in a {
        for k in [x, y] {
            if k != j
                && b.iter().any(|e| e.0 == k || e.1 == k)
                && !a
                    .iter()
                    .any(|&Edge(l, r)| (l == j && r == k) || (l == k && r == j))
            {
                return false;
            }
        }
        if x == j || y == j {
            continue;
        }
        if b.iter()
            .any(|&Edge(l, r)| (l == x && r == y) || (l == y && r == x))
        {
            return false;
        }
        let edge = sub(p[y], p[x]);
        let normal = |v: usize| cross(edge, sub(p[v], p[x]));
        let old = normal(i);
        let new = normal(j);
        let alignment = dot(old, new);
        if alignment <= 0. || alignment * alignment < 0.04 * dot(old, old) * dot(new, new) {
            return false;
        }
        if !m.texcoords.is_empty() && uv(m, i, x, y) != 0. && uv(m, i, x, y) * uv(m, j, x, y) <= 0.
        {
            return false;
        }
    }
    true
}

pub(super) fn boundary(a: &Fan) -> Option<Option<Edge>> {
    if a.is_empty() || a.len() > 64 {
        return None;
    }
    let mut left = None;
    let mut right = None;
    for &Edge(x, y) in a {
        if !a.iter().any(|e| e.1 == x) && left.replace(x).is_some() {
            return None;
        }
        if !a.iter().any(|e| e.0 == y) && right.replace(y).is_some() {
            return None;
        }
    }
    match (left, right) {
        (None, None) => Some(None),
        (Some(x), Some(y)) if x != y => Some(Some(Edge(x, y))),
        _ => None,
    }
}
