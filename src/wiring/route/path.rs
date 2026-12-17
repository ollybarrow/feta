use super::{check_overlap, norm, Route, EPS};
use crate::model::math::{add, cross, dot, scale, sub, unit, V};
use std::f64::consts::PI;

// An arc that turns through angle A trims radius * tan(A / 2) from
// *each* adjacent straight. Limit both arcs on a short segment together.
#[derive(Clone, Copy, Default)]
struct Corner {
    angle: f64,
    factor: f64,
    radius: f64,
}

impl Corner {
    fn trim(self) -> f64 {
        self.radius * self.factor
    }
}

pub(super) struct Path {
    vertices: Vec<V>,
    corners: Vec<Corner>,
    pub(super) lead: f64,
    pub(super) radius: f64,
}

impl Path {
    pub(super) fn fit(controls: &[V], lead: f64, bend: f64) -> Option<Self> {
        // Discard redundant points before allocating space for bends.
        let mut vertices = vec![controls[0]];
        for &p in &controls[1..] {
            let n = vertices.len();
            let q = vertices[n - 1];
            if norm(sub(p, q)) <= EPS {
                continue;
            }
            if n >= 2 {
                let a = unit(sub(q, vertices[n - 2]))?;
                let b = unit(sub(p, q))?;
                if norm(cross(a, b)) < EPS {
                    if dot(a, b) < 0. {
                        return None;
                    }
                    vertices.pop();
                }
            }
            vertices.push(p);
        }
        let last = vertices.len().checked_sub(1)?;
        if last == 0 {
            return None;
        }
        let mut corners = vec![Corner::default(); vertices.len()];
        for (i, w) in vertices.windows(3).enumerate() {
            let a = unit(sub(w[1], w[0]))?;
            let b = unit(sub(w[2], w[1]))?;
            let angle = norm(cross(a, b)).atan2(dot(a, b));
            corners[i + 1] = Corner {
                angle,
                factor: (angle / 2.).tan(),
                radius: bend,
            };
        }
        let mut radius = bend;
        for (i, pair) in vertices.windows(2).enumerate() {
            let span = norm(sub(pair[1], pair[0]));
            let demand = corners[i].factor + corners[i + 1].factor;
            if demand == 0. {
                continue;
            }
            // Keep a straight exit even when a full lead would consume the
            // entire leg. Report any shortening on the selected route.
            let reserve = if i == 0 || i + 1 == last {
                lead.min(span * 0.2)
            } else {
                0.
            };
            let limit = (span - reserve) / demand;
            for c in &mut corners[i..=i + 1] {
                c.radius = c.radius.min(limit);
            }
            radius = radius.min(limit);
        }
        let shortest = (norm(sub(vertices[1], vertices[0])) - corners[1].trim())
            .min(norm(sub(vertices[last - 1], vertices[last])) - corners[last - 1].trim());
        Some(Self {
            vertices,
            corners,
            lead: shortest,
            radius,
        })
    }

    pub(super) fn sample(&self, lead: f64, bend: f64, diameter: f64) -> Result<Route, String> {
        let mut warnings = Vec::new();
        if self.radius + EPS < bend {
            warnings.push(format!(
                "Bend radius reduced to {:.3} mm (requested {bend:.3} mm). Space the guides farther apart.",
                self.radius
            ));
        }
        if self.lead + EPS < lead && self.vertices.len() > 2 {
            warnings.push(format!(
                "Shortest straight exit is {:.3} mm (requested {lead:.3} mm).",
                self.lead
            ));
        }

        // Allow one additional ring for the start of each arc. The maximum
        // number of controls is 68, keeping the loft within 1024 rings.
        let bends = self.vertices.len() - 2;
        let per_half_turn = (1022 / bends.max(1) - 1).min(24);
        let mut points = vec![self.vertices[0]];
        let mut length = 0.;
        for (i, w) in self.vertices.windows(3).enumerate() {
            let corner = self.corners[i + 1];
            let incoming = unit(sub(w[1], w[0])).ok_or("invalid incoming wire segment")?;
            let outgoing = unit(sub(w[2], w[1])).ok_or("invalid outgoing wire segment")?;
            let inward = unit(cross(cross(incoming, outgoing), incoming))
                .ok_or("wire turns back on itself")?;
            let a = sub(w[1], scale(incoming, corner.trim()));
            let b = add(w[1], scale(outgoing, corner.trim()));
            let gap = norm(sub(a, *points.last().unwrap()));
            if gap > EPS {
                points.push(a);
            }
            // Analytic arc length is independent of the tessellation density.
            length += gap + corner.radius * corner.angle;
            let steps = (corner.angle / PI * per_half_turn as f64).ceil() as usize;
            for j in 1..steps {
                let t = corner.angle * j as f64 / steps as f64;
                let (sin, cos) = t.sin_cos();
                let delta = add(scale(incoming, sin), scale(inward, 1. - cos));
                points.push(add(a, scale(delta, corner.radius)));
            }
            points.push(b);
        }
        let end = *self.vertices.last().unwrap();
        length += norm(sub(end, *points.last().unwrap()));
        points.push(end);
        check_overlap(&points, diameter)?;
        Ok(Route {
            length,
            points,
            min_bend: (bends > 0).then_some(self.radius),
            warnings,
        })
    }
}
