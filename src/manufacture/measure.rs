//! Face-centre thickness sampling and Y-up support screening.
use super::topology::{Face, Geometry};
use crate::{
    collision::bvh::{self, Bounds, Node},
    model::math::{add, cross, dot, scale, sub, unit, V},
};
use serde::Serialize;

#[derive(Default, Serialize)]
pub(super) struct Walls {
    pub min_wall_mm: Option<f64>,
    pub thinnest_face: Option<usize>,
    pub thinnest_segment_mm: Option<[V; 2]>,
    pub samples: usize,
    pub opposing_hits: usize,
    pub thin_samples: usize,
    pub budget_exhausted: bool,
}

struct Ray {
    origin: V,
    dir: V,
    from: Face,
    closest: f64,
    opposing: bool,
}

impl Ray {
    fn overlaps(&self, bounds: Bounds) -> bool {
        let (mut near, mut far) = (0_f64, self.closest);
        for i in 0..3 {
            let a = bounds.low[i] - self.origin[i];
            let b = bounds.high[i] - self.origin[i];
            let d = self.dir[i];
            if d == 0. {
                if a > 0. || b < 0. {
                    return false;
                }
            } else {
                let (a, b) = if d < 0. {
                    (b / d, a / d)
                } else {
                    (a / d, b / d)
                };
                near = near.max(a);
                far = far.min(b);
                if far < near {
                    return false;
                }
            }
        }
        true
    }

    fn intersect(&mut self, [a, b, c]: [V; 3]) {
        let (ab, ac) = (sub(b, a), sub(c, a));
        let p = cross(self.dir, ac);
        let det = dot(ab, p);
        if det == 0. {
            return;
        }
        let t = sub(self.origin, a);
        let q = cross(t, ab);
        let u = dot(t, p) / det;
        let v = dot(self.dir, q) / det;
        if u < -1e-10 || v < -1e-10 || u + v > 1. + 1e-10 {
            return;
        }
        let distance = dot(ac, q) / det;
        if distance > 0. && distance < self.closest {
            self.closest = distance;
            // Never look through an intervening surface to a farther hit.
            self.opposing = unit(cross(ab, ac)).is_some_and(|n| dot(self.dir, n) >= 0.25);
        }
    }
}

pub(super) fn walls(g: &Geometry, wall_mm: f64) -> Walls {
    let mut faces = g.faces.clone();
    let mut nodes = Vec::new();
    let root = bvh::build(&mut nodes, 0, &mut faces, &g.points);
    let bounds = bvh::refit(&nodes, &faces, &g.points);
    let mut stack = Vec::new();
    let mut out = Walls::default();
    let count = faces.len().min(2048);
    // Also bound traversal work on meshes with many overlapping bounds.
    let mut visits = count * 2048;
    for s in 0..count {
        let index = (s as u64 * faces.len() as u64 / count as u64) as usize;
        let from = g.faces[index];
        let [a, b, c] = g.vertices(from);
        let normal = unit(cross(sub(b, a), sub(c, a))).expect("validated triangle");
        let mut ray = Ray {
            origin: scale(add(add(a, b), c), 1. / 3.),
            dir: scale(normal, -1.),
            from,
            closest: f64::INFINITY,
            opposing: false,
        };
        stack.push(root);
        while let Some(node) = stack.pop() {
            if visits == 0 {
                out.budget_exhausted = true;
                return out;
            }
            visits -= 1;
            if !ray.overlaps(bounds[node]) {
                continue;
            }
            match &nodes[node] {
                Node::Branch(l, r) => stack.extend([l, r]),
                Node::Leaf(range) => {
                    for &f in &faces[range.clone()] {
                        if f != ray.from {
                            ray.intersect(g.vertices(f));
                        }
                    }
                }
            }
        }
        out.samples += 1;
        if ray.opposing {
            out.opposing_hits += 1;
            let mm = ray.closest * 1000.;
            if out.min_wall_mm.is_none_or(|d| mm < d) {
                out.min_wall_mm = Some(mm);
                out.thinnest_face = Some(index);
                out.thinnest_segment_mm = Some([
                    scale(ray.origin, 1000.),
                    add(scale(ray.origin, 1000.), scale(ray.dir, mm)),
                ]);
            }
            if mm < wall_mm * (1. - 1e-6) {
                out.thin_samples += 1;
            }
        }
    }
    out
}

#[derive(Default, Serialize)]
pub(super) struct Overhang {
    pub overhang_faces: usize,
    pub overhang_area_mm2: f64,
    pub max_overhang_deg: f64,
}

pub(super) fn overhang(g: &Geometry, plate: f64, limit: f64) -> Overhang {
    let mut report = Overhang::default();
    for &face in &g.faces {
        let [a, b, c] = g.vertices(face);
        if a[1].max(b[1]).max(c[1]) <= plate + 1e-9 {
            continue;
        }
        let n = cross(sub(b, a), sub(c, a));
        if n[1] >= 0. {
            continue;
        }
        let area2 = dot(n, n).sqrt();
        let angle = (-n[1] / area2).min(1.).asin().to_degrees();
        report.max_overhang_deg = report.max_overhang_deg.max(angle);
        if angle > limit + 1e-6 {
            report.overhang_faces += 1;
            report.overhang_area_mm2 += area2 * 500_000.;
        }
    }
    report
}
