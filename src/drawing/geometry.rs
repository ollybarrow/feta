use super::{visibility, Point, Segment, View};
use crate::model::{
    math::{cross, dot, scale, sub, unit, V},
    Mesh,
};
use std::collections::{HashMap, HashSet};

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

// Weld positions rather than indices. A box can store three copies of a
// corner for shading, and a lathe can have multiple UVs at its seam.
fn project(
    mesh: &Mesh,
    view: View,
    edges: &mut Vec<[V; 2]>,
    faces: &mut Vec<[V; 3]>,
) -> Result<(), String> {
    let mut positions = Vec::new();
    let mut weld = HashMap::new();
    let indices: Vec<_> = mesh
        .positions
        .iter()
        .map(|&p| {
            let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
            *weld.entry(key).or_insert_with(|| {
                positions.push(view.project(p));
                positions.len() - 1
            })
        })
        .collect();
    let mut incident = HashMap::<[usize; 2], (V, bool)>::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let ids = tri.map(|i| indices[i as usize]);
        let points @ [a, b, c] = ids.map(|i| positions[i]);
        let normal = unit(cross(sub(b, a), sub(c, a)))
            .ok_or_else(|| format!("degenerate triangle in part {:?}", mesh.name))?;
        if normal[2] != 0. {
            faces.push(points);
        }
        for i in 0..3 {
            let (a, b) = (ids[i], ids[(i + 1) % 3]);
            // Orient both face normals with respect to the same edge. Opposite
            // signs in depth mean the faces project to opposite sides.
            let (key, n) = if a < b {
                ([a, b], normal)
            } else {
                ([b, a], scale(normal, -1.))
            };
            incident
                .entry(key)
                .and_modify(|(m, show)| {
                    // Keep silhouettes and sharp folds. Suppress diagonals on
                    // flats and the small changes of normal along sampled curves.
                    let silhouette = m[2] * n[2] > 0. || (m[2] == 0.) != (n[2] == 0.);
                    *show = dot(*m, n) > -30f64.to_radians().cos() || silhouette;
                })
                .or_insert((n, true));
        }
    }
    for (ids, (_, show)) in incident {
        if show {
            let pair = ids.map(|i| positions[i]);
            if pair[0][..2] != pair[1][..2] {
                edges.push(pair);
            }
        }
    }
    Ok(())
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
mod tests {
    use super::*;

    #[test]
    fn slicing_interpolates_shared_diagonals_and_preserves_world_axes() {
        let mesh = Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 1.], [1., 1., 1.], [0., 1., 0.]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        };
        for (view, expected) in [
            (View::Front, [[250., 0.], [250., 1000.]]),
            (View::Side, [[-250., 0.], [-250., 1000.]]),
            (View::Top, [[0., 0.], [1000., -1000.]]),
        ] {
            let lines = draw(&[&mesh], view, Some(250.)).unwrap();
            assert_eq!(lines.len(), 1);
            assert!(lines[0].contains(&expected[0]) && lines[0].contains(&expected[1]));
        }
    }

    #[test]
    fn projection_drops_coplanar_seams_and_clips_hidden_edges() {
        let back = Mesh {
            positions: vec![[-2., 0., 0.], [2., 0., 0.], [2., 1., 0.], [-2., 1., 0.]],
            indices: vec![0, 1, 2, 0, 3, 2],
            ..Default::default()
        };
        // Opposite winding on the two triangles still covers the rear face.
        let front = Mesh {
            positions: vec![[-1., -1., 1.], [1., -1., 1.], [1., 2., 1.], [-1., 2., 1.]],
            ..back.clone()
        };
        let lines = draw(&[&front, &back], View::Front, None).unwrap();
        assert_eq!(lines.len(), 10); // four in front, six exposed in back
        let mut spans: Vec<_> = lines
            .iter()
            .filter(|s| s[0][1] == 0. && s[1][1] == 0.)
            .map(|s| {
                let [a, b] = s.map(|p| p[0]);
                [a.min(b), a.max(b)]
            })
            .collect();
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(spans, [[-2000., -1000.], [1000., 2000.]]);
    }

    #[test]
    fn section_in_a_cap_keeps_its_perimeter_without_its_diagonal() {
        let mesh = Mesh {
            positions: vec![[0., 0., 0.1], [1., 0., 0.1], [1., 1., 0.1], [0., 1., 0.1]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        };
        let lines = draw(&[&mesh], View::Front, Some(100.)).unwrap();
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|[a, b]| a[0] == b[0] || a[1] == b[1]));
        assert!(draw(&[&mesh], View::Front, Some(99.)).unwrap().is_empty());
    }
}
