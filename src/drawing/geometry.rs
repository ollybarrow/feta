use super::{visibility, Point, Segment, View};
use crate::model::{
    math::{cross, dot, scale, sub, unit, V},
    Mesh,
};
use std::collections::{HashMap, HashSet};

mod projection;
use projection::project;

pub(super) fn draw(
    meshes: &[&Mesh],
    view: View,
    section: Option<f64>,
) -> Result<Vec<Segment>, String> {
    let mut lines = Vec::new();
    if let Some(depth) = section {
        for mesh in meshes {
            slice(mesh, view, depth, &mut lines);
        }
    } else {
        let mut edges = Vec::new();
        let mut faces = Vec::new();
        for mesh in meshes {
            project(mesh, view, &mut edges, &mut faces)?;
        }
        lines = visibility::visible(&edges, &mut faces)?;
    }
    Ok(join(lines))
}

type Key = [u64; 2];

fn key([x, y]: Point) -> Key {
    [x, y].map(|x| if x == 0. { 0 } else { x.to_bits() })
}

fn point(k: Key) -> Point {
    k.map(f64::from_bits)
}

fn ordered(a: Key, b: Key) -> [Key; 2] {
    if a < b {
        [a, b]
    } else {
        [b, a]
    }
}

// A section is the actual triangle/plane intersection, not a depth-clipped
// projection. Handle a plane coincident with a cap by keeping its perimeter.
fn slice(mesh: &Mesh, view: View, plane: f64, lines: &mut Vec<Segment>) {
    let mut coplanar = HashMap::<[Key; 2], usize>::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let p = tri.map(|i| {
            let [x, y, z] = view.project(mesh.positions[i as usize]);
            // Snap only when the requested depth names this same f32 plane.
            let d = if (z / 1000.) as f32 == (plane / 1000.) as f32 {
                0.
            } else {
                z - plane
            };
            [x, y, d]
        });
        if p.iter().all(|v| v[2] == 0.) {
            let k = p.map(|[x, y, _]| key([x, y]));
            for i in 0..3 {
                *coplanar.entry(ordered(k[i], k[(i + 1) % 3])).or_default() += 1;
            }
            continue;
        }
        let mut segment = [[0.; 2]; 2];
        let mut count = 0;
        for i in 0..3 {
            let (a, b) = (p[i], p[(i + 1) % 3]);
            if a[2] == 0. {
                segment[count] = [a[0], a[1]];
            } else if a[2] * b[2] < 0. {
                // Interpolate shared edges in the same direction on both faces.
                let (a, b) = if a[2] < b[2] { (a, b) } else { (b, a) };
                let t = -a[2] / (b[2] - a[2]);
                segment[count] = std::array::from_fn(|j| a[j] + t * (b[j] - a[j]));
            } else {
                continue;
            }
            count += 1;
        }
        if count == 2 {
            lines.push(segment);
        }
    }
    lines.extend(
        coplanar
            .into_iter()
            .filter(|(_, n)| *n == 1)
            .map(|(k, _)| k.map(point)),
    );
}

// Remove duplicates and join straight sections split by triangle diagonals.
// Stop at junctions, preserving separate branches in open or crossing meshes.
fn join(lines: Vec<Segment>) -> Vec<Segment> {
    let mut unique = HashSet::new();
    let mut adjacent = HashMap::<Key, Vec<Key>>::new();
    for [a, b] in lines {
        let (a, b) = (key(a), key(b));
        if a != b && unique.insert(ordered(a, b)) {
            adjacent.entry(a).or_default().push(b);
            adjacent.entry(b).or_default().push(a);
        }
    }
    let mut sorted: Vec<_> = unique.iter().copied().collect();
    sorted.sort_unstable();
    let mut result = Vec::new();
    for pair in sorted {
        if !unique.remove(&pair) {
            continue;
        }
        let mut ends = pair;
        for i in 0..2 {
            let (mut prev, mut at) = (pair[1 - i], pair[i]);
            while let &[a, b] = adjacent[&at].as_slice() {
                let next = if a == prev { b } else { a };
                let [p, q, r] = [prev, at, next].map(point);
                let (x, y) = (q[0] - p[0], q[1] - p[1]);
                let (u, v) = (r[0] - q[0], r[1] - q[1]);
                let dot = x * u + y * v;
                if dot <= 0.
                    || (x * v - y * u).abs() > 1e-10 * dot
                    || !unique.remove(&ordered(at, next))
                {
                    break;
                }
                prev = at;
                at = next;
            }
            ends[i] = at;
        }
        result.push(ends.map(point));
    }
    result
}

#[cfg(test)]
mod tests;
