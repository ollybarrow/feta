//! For disjoint triangles a closest pair is vertex–face or edge–edge.
//! An edge can also pierce the other triangle away from all its edges.
use super::{Search, V};
use crate::model::math::{add, cross, dot, scale, sub};

type Triangle = [V; 3];

fn edges([a, b, c]: Triangle) -> [(V, V); 3] {
    [(a, b), (b, c), (c, a)]
}

impl Search {
    fn consider(&mut self, a: V, b: V, reverse: bool) {
        let diff = sub(a, b);
        let d2 = dot(diff, diff);
        if d2 <= self.limit2 {
            self.limit2 = d2;
            self.points = Some(if reverse { (b, a) } else { (a, b) });
        }
    }

    fn against_face(&mut self, vertices: Triangle, face: Triangle, reverse: bool) {
        let [a, b, c] = face;
        let normal = cross(sub(b, a), sub(c, a));
        let norm2 = dot(normal, normal);
        if norm2 == 0. {
            // Degenerate triangles are still covered by edge tests.
            return;
        }
        let inside = |p| {
            edges(face)
                .iter()
                .all(|&(x, y)| dot(cross(sub(y, x), sub(p, x)), normal) >= 0.)
        };
        let signed = |p| dot(sub(p, a), normal);
        for (p, q) in edges(vertices) {
            let (dp, dq) = (signed(p), signed(q));
            if (dp > 0. && dq < 0.) || (dp < 0. && dq > 0.) {
                let hit = add(p, scale(sub(q, p), dp / (dp - dq)));
                if inside(hit) {
                    self.consider(hit, hit, reverse);
                    return;
                }
            }
            if dp * dp <= self.limit2 * norm2 {
                let projected = sub(p, scale(normal, dp / norm2));
                if inside(projected) {
                    self.consider(p, projected, reverse);
                }
            }
        }
    }

    fn against_edges(&mut self, vertices: Triangle, tri: Triangle, reverse: bool) {
        for (a, b) in edges(tri) {
            let dir = sub(b, a);
            let length2 = dot(dir, dir);
            for p in vertices {
                let t = if length2 == 0. {
                    0.
                } else {
                    (dot(sub(p, a), dir) / length2).clamp(0., 1.)
                };
                self.consider(p, add(a, scale(dir, t)), reverse);
            }
        }
    }

    pub(super) fn triangles(&mut self, a: Triangle, b: Triangle) {
        self.against_face(a, b, false);
        if self.contact() {
            return;
        }
        self.against_face(b, a, true);
        if self.contact() {
            return;
        }
        // Endpoints include the parallel, coplanar and zero-length cases.
        self.against_edges(a, b, false);
        self.against_edges(b, a, true);
        if self.contact() {
            return;
        }
        // Closest points interior to both segments, including coplanar crossings.
        for (p, end) in edges(a) {
            let u = sub(end, p);
            for (q, end) in edges(b) {
                let v = sub(end, q);
                let n = cross(u, v);
                let n2 = dot(n, n);
                if n2 == 0. {
                    continue;
                }
                let w = sub(q, p);
                let s = dot(cross(w, v), n) / n2;
                let t = dot(cross(w, u), n) / n2;
                if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
                    self.consider(add(p, scale(u, s)), add(q, scale(v, t)), false);
                    if self.contact() {
                        return;
                    }
                }
            }
        }
    }
}
