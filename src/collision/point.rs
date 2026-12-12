//! Nearest triangle for surface reconstruction tests. Use the existing BVH
//! without building one collider per point or allocating during traversal.
use super::{Bounds, Node, Posed, V};
use crate::model::math::{add, cross, dot, scale, sub, unit};

fn project(p: V, [a, b, c]: [V; 3]) -> (f64, V) {
    let normal = cross(sub(b, a), sub(c, a));
    let edges = [(a, b), (b, c), (c, a)];
    let norm2 = dot(normal, normal);
    if norm2 > 0.
        && edges
            .iter()
            .all(|&(u, v)| dot(cross(sub(v, u), sub(p, u)), normal) >= 0.)
    {
        return (dot(sub(p, a), normal).powi(2) / norm2, normal);
    }
    let mut best = f64::INFINITY;
    for (u, v) in edges {
        let dir = sub(v, u);
        let len2 = dot(dir, dir);
        let t = if len2 == 0. {
            0.
        } else {
            (dot(sub(p, u), dir) / len2).clamp(0., 1.)
        };
        let delta = sub(p, add(u, scale(dir, t)));
        best = best.min(dot(delta, delta));
    }
    (best, normal)
}

struct Query {
    point: V,
    bounds: Bounds,
    distance2: f64,
    normal: Option<V>,
}
impl Query {
    fn visit(&mut self, m: &Posed<'_>, i: usize) {
        if self.bounds.gap2(&m.bounds[i]) > self.distance2 {
            return;
        }
        match &m.collider.nodes[i] {
            Node::Leaf(range) => {
                for f in range.clone() {
                    let (d, n) = project(self.point, m.face(f));
                    if d <= self.distance2 && dot(n, n) > 0. {
                        self.distance2 = d;
                        self.normal = Some(n);
                        if d == 0. {
                            break;
                        }
                    }
                }
            }
            Node::Branch(a, b) => {
                let [a, b] = if self.bounds.gap2(&m.bounds[*a]) < self.bounds.gap2(&m.bounds[*b]) {
                    [*a, *b]
                } else {
                    [*b, *a]
                };
                self.visit(m, a);
                if self.distance2 > 0. {
                    self.visit(m, b);
                }
            }
        }
    }
}
impl Posed<'_> {
    pub(crate) fn point_distance(&self, point: V, max: f64) -> Option<(f64, V)> {
        let mut q = Query {
            point,
            bounds: Bounds::of([point]),
            distance2: max * max,
            normal: None,
        };
        q.visit(self, self.bounds.len().checked_sub(1)?);
        Some((q.distance2.sqrt(), unit(q.normal?)?))
    }
}
