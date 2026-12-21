//! Nearest triangle for reconstruction and reference checks. Use the existing BVH
//! without building one collider per point or allocating during traversal.
use super::{Bounds, Node, Posed, V};
use crate::model::math::{add, cross, dot, scale, sub, unit};

fn project(p: V, [a, b, c]: [V; 3]) -> (f64, V, V) {
    let normal = cross(sub(b, a), sub(c, a));
    let edges = [(a, b), (b, c), (c, a)];
    let norm2 = dot(normal, normal);
    if norm2 > 0.
        && edges
            .iter()
            .all(|&(u, v)| dot(cross(sub(v, u), sub(p, u)), normal) >= 0.)
    {
        let d = dot(sub(p, a), normal);
        return (d.powi(2) / norm2, normal, sub(p, scale(normal, d / norm2)));
    }
    let mut best = f64::INFINITY;
    let mut closest = a;
    for (u, v) in edges {
        let dir = sub(v, u);
        let len2 = dot(dir, dir);
        let t = if len2 == 0. {
            0.
        } else {
            (dot(sub(p, u), dir) / len2).clamp(0., 1.)
        };
        let point = add(u, scale(dir, t));
        let delta = sub(p, point);
        let distance2 = dot(delta, delta);
        if distance2 < best {
            best = distance2;
            closest = point;
        }
    }
    (best, normal, closest)
}

struct Query {
    point: V,
    bounds: Bounds,
    distance2: f64,
    hit: Option<(V, V)>,
}
impl Query {
    fn visit(
        &mut self,
        m: &Posed<'_>,
        i: usize,
        remaining: &mut usize,
    ) -> Result<(), &'static str> {
        *remaining = remaining.checked_sub(1).ok_or(
            "surface query budget exceeded. Split the reference points into smaller batches",
        )?;
        if self.bounds.gap2(&m.bounds[i]) > self.distance2 {
            return Ok(());
        }
        match &m.collider.nodes[i] {
            Node::Leaf(range) => {
                for f in range.clone() {
                    let (d, n, closest) = project(self.point, m.face(f));
                    if d <= self.distance2 && dot(n, n) > 0. {
                        self.distance2 = d;
                        self.hit = Some((n, closest));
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
                self.visit(m, a, remaining)?;
                if self.distance2 > 0. {
                    self.visit(m, b, remaining)?;
                }
            }
        }
        Ok(())
    }
}
impl Posed<'_> {
    fn point_query(
        &self,
        point: V,
        max: f64,
        remaining: &mut usize,
    ) -> Result<Query, &'static str> {
        let mut q = Query {
            point,
            bounds: Bounds::of([point]),
            distance2: max * max,
            hit: None,
        };
        q.visit(
            self,
            self.bounds.len().checked_sub(1).ok_or("empty surface")?,
            remaining,
        )?;
        Ok(q)
    }

    pub(crate) fn point_distance(&self, point: V, max: f64) -> Option<(f64, V)> {
        let mut remaining = usize::MAX;
        let q = self.point_query(point, max, &mut remaining).ok()?;
        Some((q.distance2.sqrt(), unit(q.hit?.0)?))
    }

    /// One batch shares a node budget. Each visited leaf tests at most four faces.
    pub(crate) fn closest_point(
        &self,
        point: V,
        remaining: &mut usize,
    ) -> Result<(f64, V), &'static str> {
        let q = self.point_query(point, f64::INFINITY, remaining)?;
        let (_, closest) = q.hit.ok_or("surface has no non-degenerate triangles")?;
        Ok((q.distance2.sqrt(), closest))
    }
}

#[test]
fn closest_point_budgets_cover_whole_batches_and_keep_threshold_queries_intact() {
    let collider = super::Collider::new(&super::Mesh {
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        indices: vec![0, 1, 2],
        ..Default::default()
    });
    let surface = collider.posed(std::convert::identity);
    let p = [0.25, 0.25, 1.];
    let mut remaining = 1;
    assert_eq!(
        surface.closest_point(p, &mut remaining).unwrap(),
        (1., [0.25, 0.25, 0.])
    );
    assert!(surface.closest_point(p, &mut remaining).is_err());
    assert!(surface.point_distance(p, 0.99).is_none());
    assert_eq!(surface.point_distance(p, 1.), Some((1., [0., 0., 1.])));
}
