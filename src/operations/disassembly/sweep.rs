//! Continuous translation of closed solids along a world axis. For a ray in
//! the common projection, +Z is blocked exactly when some point of B is above
//! some point of A. The two extreme points lie on the boundary, so testing
//! all overlapping projected face pairs also handles hollows and containment.
use crate::{
    collision::bvh::{self, Bounds, Face, Node},
    model::{
        math::{cross, dot, sub, V},
        Mesh,
    },
    operations::Fault,
};
use std::collections::HashMap;

const PLUS: u8 = 1;
const MINUS: u8 = 2;
const BOTH: u8 = PLUS | MINUS;
const MAX_TRIANGLES: usize = 400_000;

struct Body<'a> {
    mesh: &'a Mesh,
    faces: Vec<Face>,
    nodes: Vec<Node>,
    bounds: Vec<Bounds>,
}

impl<'a> Body<'a> {
    fn new(mesh: &'a Mesh) -> Result<Self, Fault> {
        let points: Vec<V> = mesh.positions.iter().map(|v| v.map(f64::from)).collect();
        let (faces, remainder) = mesh.indices.as_chunks::<3>();
        if faces.is_empty()
            || !remainder.is_empty()
            || mesh.indices.iter().any(|&i| i as usize >= points.len())
            || points.iter().flatten().any(|x| !x.is_finite())
        {
            return Err("disassembly requires finite indexed triangles".into());
        }
        let mut nodes = Vec::new();
        let mut faces = faces.to_vec();
        bvh::build(&mut nodes, 0, &mut faces, &points);
        let bounds = bvh::refit(&nodes, &faces, &points);
        Ok(Self {
            mesh,
            faces,
            nodes,
            bounds,
        })
    }

    fn triangle(&self, face: Face, axis: usize) -> [V; 3] {
        face.map(|i| project(self.mesh.positions[i as usize].map(f64::from), axis))
    }
}

pub(super) struct Sweeps<'a> {
    bodies: Vec<Body<'a>>,
    results: HashMap<(usize, usize, usize), u8>,
    visits: usize,
    projections: usize,
}

impl<'a> Sweeps<'a> {
    pub(super) fn new(meshes: Vec<&'a Mesh>) -> Result<Self, Fault> {
        if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > MAX_TRIANGLES {
            return Err("disassembly supports up to 400000 triangles across the assembly".into());
        }
        Ok(Self {
            bodies: meshes
                .into_iter()
                .map(Body::new)
                .collect::<Result<_, _>>()?,
            results: HashMap::new(),
            visits: 32_000_000,
            projections: 4_000_000,
        })
    }

    pub(super) fn blocked(
        &mut self,
        moving: usize,
        fixed: usize,
        axis: usize,
        positive: bool,
    ) -> Result<bool, Fault> {
        let (a, b) = (moving.min(fixed), moving.max(fixed));
        if axis >= 3 || a == b || b >= self.bodies.len() {
            return Err("expected a valid axis and two distinct disassembly parts".into());
        }
        let key = (a, b, axis);
        let mask = if let Some(&prior) = self.results.get(&key) {
            prior
        } else {
            let mask = sweep(
                &self.bodies[a],
                &self.bodies[b],
                axis,
                &mut self.visits,
                &mut self.projections,
            )?;
            self.results.insert(key, mask);
            mask
        };
        // Interchanging the fixed and moving part reverses relative motion.
        let bit = if positive == (a == moving) {
            PLUS
        } else {
            MINUS
        };
        Ok(mask & bit != 0)
    }
}

fn project(v: V, axis: usize) -> V {
    [v[(axis + 1) % 3], v[(axis + 2) % 3], v[axis]]
}

fn contact(a: Bounds, b: Bounds) -> V {
    // Four f32 relative spacings on each world axis, including the size of
    // parts centred on the origin and the coordinate magnitude far from it.
    std::array::from_fn(|i| {
        let scale = |v: Bounds| {
            (v.high[i] - v.low[i])
                .max(v.low[i].abs())
                .max(v.high[i].abs())
        };
        4. * f64::from(f32::EPSILON) * scale(a).max(scale(b))
    })
}

fn candidates(a: Bounds, b: Bounds, axis: usize, eps: V) -> u8 {
    for i in [(axis + 1) % 3, (axis + 2) % 3] {
        if a.high[i].min(b.high[i]) - a.low[i].max(b.low[i]) <= eps[i] {
            return 0;
        }
    }
    let mut possible = 0;
    if b.high[axis] - a.low[axis] > eps[axis] {
        possible |= PLUS;
    }
    if a.high[axis] - b.low[axis] > eps[axis] {
        possible |= MINUS;
    }
    possible
}

fn spend(remaining: &mut usize) -> Result<(), Fault> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or("disassembly sweep budget exhausted. Select fewer parts or simplify the meshes")?;
    Ok(())
}

fn sweep(
    a: &Body<'_>,
    b: &Body<'_>,
    axis: usize,
    visits: &mut usize,
    projections: &mut usize,
) -> Result<u8, Fault> {
    let root = (a.nodes.len() - 1, b.nodes.len() - 1);
    let eps = contact(a.bounds[root.0], b.bounds[root.1]);
    let tol = project(eps, axis);
    let mut stack = vec![root];
    let mut found = 0;
    while let Some((i, j)) = stack.pop() {
        spend(visits)?;
        let (ab, bb) = (a.bounds[i], b.bounds[j]);
        if candidates(ab, bb, axis, eps) & !found == 0 {
            continue;
        }
        match (&a.nodes[i], &b.nodes[j]) {
            (Node::Leaf(left), Node::Leaf(right)) => {
                for &fa in &a.faces[left.clone()] {
                    let ta = a.triangle(fa, axis);
                    let ba = Bounds::of(ta);
                    for &fb in &b.faces[right.clone()] {
                        spend(visits)?;
                        let tb = b.triangle(fb, axis);
                        let possible = candidates(ba, Bounds::of(tb), 2, tol) & !found;
                        if possible == 0 {
                            continue;
                        }
                        spend(projections)?;
                        found |= directions(ta, tb, tol) & possible;
                        if found == BOTH {
                            return Ok(found);
                        }
                    }
                }
            }
            (&Node::Branch(l, r), other)
                if matches!(other, Node::Leaf(_)) || ab.span() >= bb.span() =>
            {
                stack.extend([(l, j), (r, j)]);
            }
            (_, &Node::Branch(l, r)) => stack.extend([(i, l), (i, r)]),
            _ => unreachable!("a branch and a leaf split the branch"),
        }
    }
    Ok(found)
}

fn area(u: V, v: V) -> f64 {
    let (p, q) = (u[0] * v[1], u[1] * v[0]);
    let det = p - q;
    if det.abs() <= 8. * f64::EPSILON * (p.abs() + q.abs()) {
        0.
    } else {
        det
    }
}

fn orient(t: &mut [V; 3]) -> bool {
    let d = area(sub(t[1], t[0]), sub(t[2], t[0]));
    if d < 0. {
        t.swap(1, 2);
    }
    d != 0.
}

// A projected edge separates the open interiors when all opposite vertices
// are outside or on it. Keep raw signs for subsequent intersection tests.
fn sides(a: [V; 3], b: [V; 3], tol: V) -> Option<[[f64; 3]; 3]> {
    let mut side = [[0.; 3]; 3];
    for i in 0..3 {
        let edge = sub(a[(i + 1) % 3], a[i]);
        side[i] = b.map(|v| area(edge, sub(v, a[i])));
        let margin = edge[0].abs() * tol[1] + edge[1].abs() * tol[0];
        if !side[i].iter().any(|&x| x > margin) {
            return None;
        }
    }
    Some(side)
}

// For a projected intersection, depth difference equals dot(n,d)/n.z.
// Compare the numerator directly to avoid division at grazing angles.
fn depth(u: V, v: V, d: V, tol: V) -> u8 {
    let normal = cross(u, v);
    let margin = dot(normal.map(f64::abs), tol);
    let distance = dot(normal, d) * normal[2].signum();
    if distance > margin {
        PLUS
    } else if distance < -margin {
        MINUS
    } else {
        0
    }
}

fn directions(mut a: [V; 3], mut b: [V; 3], tol: V) -> u8 {
    if !orient(&mut a) || !orient(&mut b) {
        return 0;
    }
    let (Some(ab), Some(ba)) = (sides(a, b, tol), sides(b, a, tol)) else {
        return 0;
    };
    // Depth difference is affine on the convex overlap polygon. Its extrema
    // occur at contained vertices (including boundaries) or strict crossings.
    // Collinear edges need no extra case: their endpoints are vertices.
    let mut found = 0;
    for i in 0..3 {
        if ab.iter().all(|row| row[i] >= 0.) {
            found |= depth(sub(a[1], a[0]), sub(a[2], a[0]), sub(b[i], a[0]), tol);
        }
        if ba.iter().all(|row| row[i] >= 0.) {
            found |= depth(sub(b[1], b[0]), sub(b[2], b[0]), sub(b[0], a[i]), tol);
        }
    }
    let crosses = |x: f64, y: f64| (x > 0. && y < 0.) || (x < 0. && y > 0.);
    for i in 0..3 {
        let ii = (i + 1) % 3;
        for j in 0..3 {
            let jj = (j + 1) % 3;
            if crosses(ab[i][j], ab[i][jj]) && crosses(ba[j][i], ba[j][ii]) {
                found |= depth(sub(a[ii], a[i]), sub(b[jj], b[j]), sub(b[j], a[i]), tol);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cuboid(min: [f32; 3], max: [f32; 3]) -> Mesh {
        let mut mesh = Mesh::default();
        for i in 0..8 {
            mesh.positions.push(std::array::from_fn(|j| {
                if i & (1 << j) == 0 {
                    min[j]
                } else {
                    max[j]
                }
            }));
        }
        for axis in 0..3 {
            let (x, y, z) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3), 1 << axis);
            mesh.indices.extend([
                0,
                y,
                x + y,
                0,
                x + y,
                x,
                z,
                z + x,
                z + x + y,
                z,
                z + x + y,
                z + y,
            ]);
        }
        mesh
    }

    #[test]
    fn axial_contact_and_transpose_share_a_single_traversal() {
        let part = cuboid([0.; 3], [1.; 3]);
        for axis in 0..3 {
            let mut lo = [0.; 3];
            let mut hi = [1.; 3];
            lo[axis] = 1.;
            hi[axis] = 2.;
            let other = cuboid(lo, hi);
            let mut sweeps = Sweeps::new(vec![&part, &other]).unwrap();
            assert!(sweeps.blocked(0, 1, axis, true).unwrap());
            let count = sweeps.visits;
            assert!(!sweeps.blocked(0, 1, axis, false).unwrap());
            assert!(sweeps.blocked(1, 0, axis, false).unwrap());
            assert!(!sweeps.blocked(1, 0, axis, true).unwrap());
            assert_eq!(count, sweeps.visits);
            for positive in [true, false] {
                assert!(!sweeps.blocked(0, 1, (axis + 1) % 3, positive).unwrap());
            }
        }
    }

    #[test]
    fn concave_projections_do_not_fill_their_bounding_box() {
        let pin = cuboid([-1., -1., -2.], [1., 1., -1.]);
        let mut frame = Mesh::default();
        for (x0, y0, x1, y1) in [
            (-2., -2., -1., 2.),
            (1., -2., 2., 2.),
            (-1., 1., 1., 2.),
            (-1., -2., 1., -1.),
        ] {
            let piece = cuboid([x0, y0, 0.], [x1, y1, 1.]);
            let base = frame.positions.len() as u32;
            frame.positions.extend(piece.positions);
            frame.indices.extend(piece.indices.iter().map(|i| i + base));
        }
        let wide = cuboid([-1., -1., -2.], [1.01, 1., -1.]);
        let mut sweep = Sweeps::new(vec![&pin, &frame, &wide]).unwrap();
        assert!(!sweep.blocked(0, 1, 2, true).unwrap());
        assert!(sweep.blocked(2, 1, 2, true).unwrap());
        assert!(!sweep.blocked(2, 1, 2, false).unwrap());
    }

    #[test]
    fn projected_edges_and_vertices_need_interior_overlap() {
        let a = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];
        let tol = [1e-7; 3];
        let edge = [[2., 2., 10.], [2., 0., 10.], [0., 2., 10.]];
        let vertex = [[1., 1., 10.], [2., 2., 10.], [2., 1., 10.]];
        assert_eq!(directions(a, edge, tol), 0);
        assert_eq!(directions(a, vertex, tol), 0);
        let near = edge.map(|[x, y, z]| [x - 1e-8, y, z]);
        assert_eq!(directions(a, near, tol), 0);
        let overlap = edge.map(|[x, y, z]| [x - 1e-4, y, z]);
        assert_eq!(directions(a, overlap, tol), PLUS);
        let parallel = [[0., 2., 4.], [2., 0., 4.], [0., 0., 4.]];
        assert_eq!(directions(a, parallel, tol), PLUS);
        assert_eq!(directions(parallel, a, tol), MINUS);
    }

    #[test]
    fn proper_edge_crossings_and_sloped_coplanar_faces() {
        // Neither projected triangle contains any vertex of the other.
        let a = [[-2., -1., 0.], [2., -1., 0.], [0., 2., 0.]];
        let b = [[-2., 1., 1.], [2., 1., 1.], [0., -2., 1.]];
        let tol = [1e-8; 3];
        assert_eq!(directions(a, b, tol), PLUS);
        assert_eq!(directions(b, a, tol), MINUS);
        let tilted = b.map(|[x, y, _]| [x, y, x]);
        assert_eq!(directions(a, tilted, tol), BOTH);
        assert_eq!(directions(tilted, a.map(|[x, y, _]| [x, y, x]), tol), 0);
    }

    #[test]
    fn containment_and_contact_tolerances_are_scale_relative() {
        for scale in [0.0001, 1., 1000.] {
            let part = cuboid([0.; 3], [scale; 3]);
            let envelope = cuboid([-scale; 3], [2. * scale; 3]);
            let fitted = cuboid([scale * (1. - f32::EPSILON), 0., 0.], [2. * scale; 3]);
            let mut sweeps = Sweeps::new(vec![&part, &envelope, &fitted]).unwrap();
            for axis in 0..3 {
                for sign in [true, false] {
                    assert!(sweeps.blocked(0, 1, axis, sign).unwrap());
                }
            }
            assert!(!sweeps.blocked(0, 2, 0, false).unwrap());
            assert!(!sweeps.blocked(0, 2, 1, true).unwrap());
        }
    }

    #[test]
    fn budget_exhaustion_returns_an_error_without_caching_partial_results() {
        let part = cuboid([0.; 3], [1.; 3]);
        let mut sweeps = Sweeps::new(vec![&part, &part]).unwrap();
        sweeps.projections = 0;
        assert!(sweeps.blocked(0, 1, 2, true).is_err());
        assert!(sweeps.results.is_empty());
        sweeps.projections = 100;
        assert!(sweeps.blocked(0, 1, 2, true).unwrap());
        sweeps.visits = 0;
        assert!(sweeps.blocked(0, 1, 1, true).is_err());
    }
}
