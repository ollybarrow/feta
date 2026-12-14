//! Round a wire's guide polygon with circular arcs tangent to both incident
//! segments. Coordinates, lengths and radii here are in millimetres.
use crate::model::math::{add, cross, dot, scale, sub, unit, V};
use std::f64::consts::{FRAC_PI_2, PI};

#[cfg(test)]
mod tests;

const EPS: f64 = 1e-7;

pub(super) struct Route {
    pub points: Vec<V>,
    pub length: f64,
    pub min_bend: Option<f64>,
    pub warnings: Vec<String>,
}

fn norm(p: V) -> f64 {
    dot(p, p).sqrt()
}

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

struct Path {
    vertices: Vec<V>,
    corners: Vec<Corner>,
    lead: f64,
    radius: f64,
}

impl Path {
    fn fit(controls: &[V], lead: f64, bend: f64) -> Option<Self> {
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

    fn sample(&self, lead: f64, bend: f64, diameter: f64) -> Result<Route, String> {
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

// Neighbouring rings are naturally close around a bend. Compare stretches
// separated by at least the length of a half circle of the wire's own radius.
fn check_overlap(points: &[V], diameter: f64) -> Result<(), String> {
    let mut distances = vec![0.];
    for pair in points.windows(2) {
        distances.push(distances.last().unwrap() + norm(sub(pair[0], pair[1])));
    }
    for (i, a) in points.windows(2).enumerate() {
        for (j, b) in points.windows(2).enumerate().skip(i + 2) {
            if distances[j] - distances[i + 1] < FRAC_PI_2 * diameter
                || (0..3).any(|k| {
                    a[0][k].min(a[1][k]) > b[0][k].max(b[1][k]) + diameter
                        || b[0][k].min(b[1][k]) > a[0][k].max(a[1][k]) + diameter
                })
            {
                continue;
            }
            if super::clearance::segment_gap2(a[0], a[1], b[0], b[1]) < diameter * diameter {
                return Err("wire crosses itself. Move the waypoints apart.".into());
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    start: V,
    start_exit: V,
    end: V,
    end_exit: V,
    via: &[V],
    lead: f64,
    bend: f64,
    diameter: f64,
) -> Result<Route, String> {
    if via.len() > 64
        || ![lead, bend, diameter]
            .iter()
            .all(|x| x.is_finite() && *x > 0.)
        || bend < diameter
    {
        return Err(
            "expected up to 64 guides, positive lead and a bend radius at least the wire diameter"
                .into(),
        );
    }
    let mut guides = vec![start];
    guides.extend_from_slice(via);
    guides.push(end);
    if guides.iter().flatten().any(|v| !v.is_finite())
        || guides.windows(2).any(|w| norm(sub(w[1], w[0])) <= EPS)
        || norm(sub(start, end)) <= EPS
    {
        return Err("wire needs distinct pins and finite, distinct consecutive guides".into());
    }
    let first = unit(start_exit).ok_or("invalid wire start direction")?;
    let last = unit(end_exit).ok_or("invalid wire end direction")?;
    // A corner control one radius beyond a straight lead gives the exact
    // requested exit at 90 degrees. Try shorter handles in cramped layouts
    // and longer handles at obtuse corners. Never move authored waypoints.
    let handles = |origin: V, direction: V, target: V| {
        let delta = sub(target, origin);
        if !via.is_empty() && norm(cross(delta, direction)) < EPS && dot(delta, direction) > 0. {
            return vec![origin];
        }
        [
            lead + bend,
            lead,
            norm(delta) / 4.,
            lead + 2. * bend,
            lead + 4. * bend,
        ]
        .map(|h| add(origin, scale(direction, h)))
        .to_vec()
    };
    let starts = handles(start, first, guides[1]);
    let ends = handles(end, last, guides[guides.len() - 2]);
    let mut best: Option<Path> = None;
    'search: for a in starts {
        for &b in &ends {
            let mut controls = vec![start, a];
            controls.extend_from_slice(via);
            controls.extend([b, end]);
            let Some(path) = Path::fit(&controls, lead, bend) else {
                continue;
            };
            // A radius equal to the wire radius collapses the inner skin.
            // Account for roundoff in tan(π/4) at a semicircular return.
            if path.radius <= diameter * 0.5 + EPS {
                continue;
            }
            if best.as_ref().is_none_or(|old| {
                path.radius > old.radius + EPS
                    || ((path.radius - old.radius).abs() <= EPS
                        && path.lead.min(lead) > old.lead + EPS)
            }) {
                let full = path.radius + EPS >= bend && path.lead + EPS >= lead;
                best = Some(path);
                if full {
                    break 'search;
                }
            }
        }
    }
    best.ok_or("wire reverses or folds too tightly. Add an offset waypoint or increase spacing.")?
        .sample(lead, bend, diameter)
}
