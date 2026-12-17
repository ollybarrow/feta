//! Round a wire's guide polygon with circular arcs tangent to both incident
//! segments. Coordinates, lengths and radii here are in millimetres.
mod path;
use crate::model::math::{add, cross, dot, scale, sub, unit, V};
use path::Path;
use std::f64::consts::FRAC_PI_2;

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
