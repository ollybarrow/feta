//! Insulation clearance in millimetres. Obstacles use world-aligned bounding
//! boxes, so a warning near a hollow or angled part needs visual inspection.
use crate::{
    collision::bvh::Bounds,
    model::{
        math::{add, cross, dot, scale, sub, V},
        Mesh,
    },
};

pub(super) struct Cable<'a> {
    pub name: &'a str,
    pub points: &'a [V],
    pub radius: f64,
    pub ignore: &'a [String],
}

fn norm2(v: V) -> f64 {
    dot(v, v)
}

fn point_gap2(point: V, a: V, b: V) -> f64 {
    let dir = sub(b, a);
    let offset = sub(point, a);
    let length2 = norm2(dir);
    if length2 == 0. {
        return norm2(offset);
    }
    let t = (dot(offset, dir) / length2).clamp(0., 1.);
    norm2(sub(offset, scale(dir, t)))
}

/// Squared distance between finite segments AB and CD.
pub(super) fn segment_gap2(a: V, b: V, c: V, d: V) -> f64 {
    let u = sub(b, a);
    let v = sub(d, c);
    let normal = cross(u, v);
    let denominator = norm2(normal);
    if denominator > 0. {
        let offset = sub(c, a);
        let s = dot(cross(offset, v), normal) / denominator;
        let t = dot(cross(offset, u), normal) / denominator;
        if (0.0..=1.).contains(&s) && (0.0..=1.).contains(&t) {
            return norm2(sub(scale(u, s), add(offset, scale(v, t))));
        }
    }
    // Parallel, zero-length or closest at an endpoint.
    point_gap2(a, c, d)
        .min(point_gap2(b, c, d))
        .min(point_gap2(c, a, b))
        .min(point_gap2(d, a, b))
}

// Between crossings of the six box planes, squared distance is one quadratic
// in the segment parameter. Minimise it on each interval, including the ends.
// Simply expanding the box by the radius would over-report at the corners.
pub(super) fn box_gap2(a: V, b: V, bounds: Bounds) -> f64 {
    let delta = sub(b, a);
    let mut cuts = [0.; 8];
    cuts[1] = 1.;
    let mut n = 2;
    for i in 0..3 {
        if delta[i] != 0. {
            for plane in [bounds.low[i], bounds.high[i]] {
                let t = (plane - a[i]) / delta[i];
                if t > 0. && t < 1. {
                    cuts[n] = t;
                    n += 1;
                }
            }
        }
    }
    cuts[..n].sort_unstable_by(f64::total_cmp);
    let mut best = f64::INFINITY;
    for interval in cuts[..n].windows(2) {
        let (lo, hi) = (interval[0], interval[1]);
        let mid = add(a, scale(delta, (lo + hi) * 0.5));
        let mut origin = [0.; 3];
        let mut velocity = [0.; 3];
        for i in 0..3 {
            let nearest = mid[i].clamp(bounds.low[i], bounds.high[i]);
            if nearest != mid[i] {
                origin[i] = a[i] - nearest;
                velocity[i] = delta[i];
            }
        }
        let speed2 = norm2(velocity);
        let t = if speed2 == 0. {
            lo
        } else {
            (-dot(origin, velocity) / speed2).clamp(lo, hi)
        };
        best = best.min(norm2(add(origin, scale(velocity, t))));
    }
    best
}

// Skip entire runs of segments whose boxes cannot improve the closest gap.
// Neighbouring runs share their common endpoint.
struct Run<'a> {
    bounds: Bounds,
    points: &'a [V],
}

fn runs(points: &[V]) -> Vec<Run<'_>> {
    let end = points.len().saturating_sub(1);
    (0..end)
        .step_by(8)
        .map(|i| {
            let points = &points[i..=(i + 8).min(end)];
            Run {
                bounds: Bounds::of(points.iter().copied()),
                points,
            }
        })
        .collect()
}

const MAX_WORK: usize = 8_000_000;
const MAX_WARNINGS: usize = 64;
struct Checks {
    remaining: usize,
    warnings: Vec<String>,
}

impl Checks {
    fn charge(&mut self, amount: usize) -> Result<(), &'static str> {
        self.remaining = self.remaining.checked_sub(amount).ok_or(
            "Wiring clearance check incomplete. Reduce the number of wires or route points.",
        )?;
        Ok(())
    }

    fn warn(&mut self, warning: String) -> Result<(), &'static str> {
        if self.warnings.len() == MAX_WARNINGS {
            return Err(
                "Wiring clearance check stopped after 64 warnings. Further conflicts may exist.",
            );
        }
        self.warnings.push(warning);
        Ok(())
    }

    fn scan(
        &mut self,
        cables: &[Cable<'_>],
        obstacles: &[&Mesh],
        clearance: f64,
    ) -> Result<(), &'static str> {
        let traces: Vec<_> = cables
            .iter()
            .map(|c| (Bounds::of(c.points.iter().copied()), runs(c.points)))
            .collect();
        let boxes: Vec<_> = obstacles
            .iter()
            .filter(|m| !m.positions.is_empty())
            .map(|m| {
                let bounds =
                    Bounds::of(m.positions.iter().map(|v| v.map(|x| f64::from(x) * 1000.)));
                (&m.name, bounds)
            })
            .collect();
        for (i, left) in cables.iter().enumerate() {
            let (a, left_runs) = &traces[i];
            for (right, (b, right_runs)) in cables[..i].iter().zip(&traces) {
                let radii = left.radius + right.radius;
                let limit = radii + clearance;
                let mut best = limit * limit;
                if a.gap2(b) >= best {
                    continue;
                }
                self.charge(left_runs.len())?;
                for one in left_runs {
                    if one.bounds.gap2(b) >= best {
                        continue;
                    }
                    self.charge(right_runs.len())?;
                    for two in right_runs {
                        if one.bounds.gap2(&two.bounds) >= best {
                            continue;
                        }
                        self.charge((one.points.len() - 1) * (two.points.len() - 1))?;
                        for p in one.points.windows(2) {
                            for q in two.points.windows(2) {
                                best = best.min(segment_gap2(p[0], p[1], q[0], q[1]));
                            }
                        }
                    }
                }
                let distance = best.sqrt();
                if distance + 1e-9 < limit {
                    let names = format!("Wires {:?} and {:?}", right.name, left.name);
                    self.warn(if distance < radii {
                        format!("{names} overlap by {:.3} mm.", radii - distance)
                    } else {
                        format!(
                            "{names} have {:.3} mm clearance, below {clearance} mm.",
                            distance - radii
                        )
                    })?;
                }
            }
            let limit = left.radius + clearance;
            for &(name, bounds) in &boxes {
                if a.gap2(&bounds) >= limit * limit || left.ignore.contains(name) {
                    continue;
                }
                // Mesh positions originate as f32 metres. Allow for coordinate
                // conversion at an exact tangency with the requested clearance.
                let eps = (f64::from(f32::EPSILON) * bounds.magnitude()).min(1e-5);
                self.charge(left_runs.len())?;
                for run in left_runs {
                    if run.bounds.gap2(&bounds) >= limit * limit {
                        continue;
                    }
                    self.charge(run.points.len() - 1)?;
                    if run
                        .points
                        .windows(2)
                        .any(|p| box_gap2(p[0], p[1], bounds).sqrt() + eps < limit)
                    {
                        self.warn(format!(
                            "Wire {:?} may violate clearance at the bounding box of part {name:?}.",
                            left.name
                        ))?;
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn check(cables: &[Cable<'_>], obstacles: &[&Mesh], clearance: f64) -> Vec<String> {
    let mut checks = Checks {
        remaining: MAX_WORK,
        warnings: vec![],
    };
    if let Err(message) = checks.scan(cables, obstacles, clearance) {
        checks.warnings.push(message.to_owned());
    }
    checks.warnings
}

#[cfg(test)]
mod tests;
