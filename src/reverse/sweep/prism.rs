//! Recover a closed polygonal extrusion even when every face has its
//! own vertices, as in STL. Both cap contours must differ by one translation.
use super::{sections::flatten, Section};
use crate::model::{math::*, Mesh, Sections, Shape};
use std::collections::HashMap;

pub(super) fn fit(m: &Mesh) -> Option<Shape> {
    let n = m.indices.len() / 12 + 1;
    if !(3..=256).contains(&n) || !m.indices.len().is_multiple_of(12) {
        return None;
    }
    let mut keys = HashMap::new();
    let mut points = Vec::with_capacity(2 * n);
    let mut triangles = Vec::with_capacity(4 * n - 4);
    for face in m.indices.chunks_exact(3) {
        let mut ids = [0; 3];
        for (at, &index) in ids.iter_mut().zip(face) {
            let p = *m.positions.get(index as usize)?;
            let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
            *at = *keys.entry(key).or_insert_with(|| {
                points.push(p.map(f64::from));
                points.len() - 1
            });
        }
        triangles.push(ids);
    }
    if points.len() != 2 * n {
        return None;
    }
    let tol = super::super::basic::Bounds::new(m).span * 0.0008;
    let mut planes: Vec<_> = triangles
        .iter()
        .map(|face| {
            let [a, b, c] = face.map(|id| points[id]);
            let normal = cross(sub(b, a), sub(c, a));
            (dot(normal, normal), normal, a)
        })
        .collect();
    // Larger faces are less sensitive to a rounded input grid.
    planes.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut visited = std::collections::HashSet::new();
    for (_, normal, origin) in planes {
        let normal = unit(normal)?;
        let depth: Vec<_> = points
            .iter()
            .map(|&p| dot(normal, sub(origin, p)))
            .collect();
        let extent = depth.iter().copied().fold(0., f64::max);
        if extent <= tol * 4.
            || depth
                .iter()
                .any(|x| x.abs() > tol && (x - extent).abs() > tol)
        {
            continue;
        }
        let start: Vec<_> = depth.iter().map(|x| x.abs() <= tol).collect();
        if start.iter().filter(|&&v| v).count() != n || !visited.insert(start.clone()) {
            continue;
        }
        if let Some(shape) = correspond(&points, &triangles, &start, tol) {
            return Some(shape);
        }
    }
    None
}

fn correspond(p: &[V], triangles: &[[usize; 3]], start: &[bool], tol: f64) -> Option<Shape> {
    let n = p.len() / 2;
    let mut edges = vec![None; p.len()];
    for &[a, b, c] in triangles {
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            if start[i] && start[j] && !start[k] && edges[i].replace(j).is_some() {
                return None;
            }
        }
    }
    let shift =
        p.iter().enumerate().fold(
            [0.; 3],
            |sum, (i, &v)| {
                if start[i] {
                    sub(sum, v)
                } else {
                    add(sum, v)
                }
            },
        );
    let delta = scale(shift, 1. / n as f64);
    let first = start.iter().position(|&v| v)?;
    let mut i = first;
    let mut used = start.to_vec();
    let mut row = Vec::with_capacity(n);
    for _ in 0..n {
        let target = add(p[i], delta);
        let k = (0..p.len()).find(|&k| {
            let d = sub(p[k], target);
            !used[k] && dot(d, d) <= tol * tol
        })?;
        used[k] = true;
        row.push(scale(add(p[i], sub(p[k], delta)), 0.5));
        i = edges[i].take()?;
    }
    if i != first || regular(&row) {
        return None;
    }
    flatten(&mut row)?;
    let end = row.iter().map(|&v| add(v, delta)).collect();
    Some(Shape::SectionLoft(Sections {
        sections: vec![row, end],
        cap_start: true,
        cap_end: true,
        flat_sides: true,
    }))
}

// A regularly sampled ellipse is better handled by a sweep or lathe.
fn regular(row: &[V]) -> bool {
    if row.len() < 8 {
        return false;
    }
    let angles: Vec<_> = (0..row.len())
        .map(|i| (std::f64::consts::TAU * i as f64 / row.len() as f64).sin_cos())
        .collect();
    let f = Section::measure(row, &angles);
    let tol2 = dot(f.a, f.a).max(dot(f.b, f.b)) * 0.0004;
    row.iter().zip(angles).all(|(&p, angle)| {
        let d = sub(sub(p, f.center), f.axes(angle)[0]);
        dot(d, d) < tol2
    })
}

#[cfg(test)]
mod tests;
