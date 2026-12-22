//! Insulation clearance in millimetres. Obstacles use world-aligned bounding
//! boxes, so a warning near a hollow or angled part needs visual inspection.
mod distance;

pub(super) use crate::collision::segment_gap2;
use crate::{
    collision::bvh::Bounds,
    model::{math::V, Mesh},
};
pub(super) use distance::box_gap2;

pub(super) struct Cable<'a> {
    pub name: &'a str,
    pub points: &'a [V],
    pub radius: f64,
    pub ignore: &'a [String],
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
