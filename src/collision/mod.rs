//! Mesh surface clearance in a shared coordinate frame. Queries inspect triangle
//! interiors as well as boundaries. A surface fully enclosed without touching
//! another has a positive gap, since this is not a solid-volume test.
pub(crate) mod bvh;
mod panel;
mod point;
mod segment;
pub(crate) use panel::check_panel;
pub(crate) use segment::segment_gap2;
#[cfg(test)]
mod tests;
mod triangle;

use crate::model::{math::V, Mesh};
use bvh::{Bounds, Face, Node};

type Positions = [V];

/// Geometry and static spatial partition, reusable across animation samples.
pub struct Collider {
    points: Vec<V>,
    faces: Vec<Face>,
    nodes: Vec<Node>,
}

/// A transformed surface with refitted bounds. Reuse across all pairs at one time.
pub struct Posed<'a> {
    collider: &'a Collider,
    points: Vec<V>,
    bounds: Vec<Bounds>,
}

/// Gap and nearest points on the first and second surfaces, respectively.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub distance: f64,
    pub a: V,
    pub b: V,
}

impl Collider {
    pub(crate) fn face_count(&self) -> usize {
        self.faces.len()
    }

    pub(crate) fn bounds(&self) -> Bounds {
        Bounds::of(self.points.iter().copied())
    }

    /// Construct from a validated, indexed Feta mesh.
    pub fn new(mesh: &Mesh) -> Self {
        let points = mesh
            .positions
            .iter()
            .map(|v| v.map(f64::from))
            .collect::<Vec<_>>();
        let mut faces = mesh.indices.as_chunks::<3>().0.to_vec();
        let mut nodes = Vec::new();
        bvh::build(&mut nodes, 0, &mut faces, &points);
        Self {
            points,
            faces,
            nodes,
        }
    }

    /// Transform each vertex from rest to its sampled world position.
    pub fn posed(&self, transform: impl Fn(V) -> V) -> Posed<'_> {
        let points = self
            .points
            .iter()
            .copied()
            .map(transform)
            .collect::<Vec<_>>();
        let bounds = bvh::refit(&self.nodes, &self.faces, &points);
        Posed {
            collider: self,
            points,
            bounds,
        }
    }
}

impl Posed<'_> {
    /// Find the nearest surface pair within an inclusive threshold. Use zero
    /// for contact, or positive infinity for the unconstrained nearest pair.
    pub fn closest(&self, other: &Posed<'_>, threshold: f64) -> Option<Hit> {
        self.closest_bounded(other, threshold, &mut None)
            .expect("unlimited search")
    }

    // Bound actual traversal work across repeated poses. A visited leaf
    // pair compares at most 4 x 4 triangles, even for coincident surfaces.
    pub(crate) fn closest_bounded(
        &self,
        other: &Posed<'_>,
        threshold: f64,
        budget: &mut Option<usize>,
    ) -> Result<Option<Hit>, &'static str> {
        if threshold.is_nan()
            || threshold < 0.0
            || self.collider.faces.is_empty()
            || other.collider.faces.is_empty()
        {
            return Ok(None);
        }
        let (i, j) = (self.bounds.len() - 1, other.bounds.len() - 1);
        // Allow floating-point roundoff at contact, including after rotation.
        let eps = 32. * f64::EPSILON * self.bounds[i].magnitude().max(other.bounds[j].magnitude());
        let mut search = Search {
            // Round the squared search limit out, then compare the final gap.
            limit2: (threshold + eps).powi(2),
            epsilon2: eps * eps,
            points: None,
        };
        search.visit(self, other, i, j, budget)?;
        let Some((a, b)) = search.points else {
            return Ok(None);
        };
        let distance = if search.contact() {
            0.
        } else {
            search.limit2.sqrt()
        };
        Ok((distance <= threshold).then_some(Hit { distance, a, b }))
    }

    fn face(&self, index: usize) -> [V; 3] {
        self.collider.faces[index].map(|i| self.points[i as usize])
    }
}

struct Search {
    limit2: f64,
    epsilon2: f64,
    points: Option<(V, V)>,
}

impl Search {
    fn contact(&self) -> bool {
        self.limit2 <= self.epsilon2 && self.points.is_some()
    }

    fn visit(
        &mut self,
        a: &Posed<'_>,
        b: &Posed<'_>,
        i: usize,
        j: usize,
        budget: &mut Option<usize>,
    ) -> Result<(), &'static str> {
        if let Some(remaining) = budget {
            *remaining = remaining
                .checked_sub(1)
                .ok_or("clearance search exceeded triangle traversal budget")?;
        }
        let (ab, bb) = (&a.bounds[i], &b.bounds[j]);
        if ab.gap2(bb) > self.limit2 || self.contact() {
            return Ok(());
        }
        let (one, two) = match (&a.collider.nodes[i], &b.collider.nodes[j]) {
            (Node::Leaf(left), Node::Leaf(right)) => {
                for x in left.clone() {
                    let f = a.face(x);
                    let bounds = Bounds::of(f);
                    if bounds.gap2(bb) > self.limit2 {
                        continue;
                    }
                    for y in right.clone() {
                        let g = b.face(y);
                        if bounds.gap2(&Bounds::of(g)) <= self.limit2 {
                            self.triangles(f, g);
                            if self.contact() {
                                return Ok(());
                            }
                        }
                    }
                }
                return Ok(());
            }
            (Node::Branch(x, y), Node::Branch(..)) if ab.span() > bb.span() => ((*x, j), (*y, j)),
            (_, Node::Branch(x, y)) => ((i, *x), (i, *y)),
            (Node::Branch(x, y), _) => ((*x, j), (*y, j)),
        };
        // Nearer bounds first to tighten the upper bound for the second visit.
        let gap = |(x, y): (usize, usize)| a.bounds[x].gap2(&b.bounds[y]);
        let (near, far) = if gap(one) < gap(two) {
            (one, two)
        } else {
            (two, one)
        };
        self.visit(a, b, near.0, near.1, budget)?;
        self.visit(a, b, far.0, far.1, budget)
    }
}
