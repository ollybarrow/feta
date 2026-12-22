//! Continuous translation of closed solids along a world axis. For a ray in
//! the common projection, +Z is blocked exactly when some point of B is above
//! some point of A. The two extreme points lie on the boundary, so testing
//! all overlapping projected face pairs also handles hollows and containment.
mod projection;
#[cfg(test)]
mod tests;

use crate::{
    collision::bvh::{self, Bounds, Face, Node},
    model::{math::V, Mesh},
    operations::Fault,
};
use projection::{candidates, contact, directions, project};
use std::collections::HashMap;

const PLUS: u8 = 1;
const MINUS: u8 = 2;
const BOTH: u8 = PLUS | MINUS;
pub(super) const MAX_TRIANGLES: usize = 400_000;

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
