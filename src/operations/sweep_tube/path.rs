//! Exact tangencies on an open guide polygon. Distances are in mm.
use super::{Budget, Fault, V};
use crate::model::math::{add, cross, dot, scale, sub, unit};
use serde_json::{json, Value};
use std::f64::consts::PI;

#[derive(Clone, Copy)]
pub(super) struct Station {
    pub point: V,
    pub tangent: V,
    turn: f64,
    sag: f64,
}

pub(super) struct Route {
    pub stations: Vec<Station>,
    pub bends: Vec<Value>,
    pub straights: Vec<f64>,
    pub length: f64,
}

fn norm(v: V) -> f64 {
    dot(v, v).sqrt()
}

pub(super) fn build(p: &[V], radii: &[f64], budget: &mut Budget) -> Result<Route, Fault> {
    let directions = p
        .windows(2)
        .map(|pair| {
            unit(sub(pair[1], pair[0])).ok_or("successive points in path_mm must be distinct")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut stations = vec![Station {
        point: p[0],
        tangent: directions[0],
        turn: 0.,
        sag: 0.,
    }];
    let mut bends = Vec::new();
    let mut straights = Vec::new();
    let mut length = 0.;
    let mut turn = 0.;
    let mut last_normal = None;
    let mut previous_trim = 0.;
    for (i, &a) in directions.iter().enumerate() {
        let corner = p[i + 1];
        let radius = radii.get(i).copied().unwrap_or(0.);
        let b = directions.get(i + 1).copied().unwrap_or(a);
        let axis = cross(a, b);
        let sine = norm(axis);
        let cosine = dot(a, b);
        if radius > 0. && sine < 1e-9 {
            return Err(
                format!("remove straight or reversing corner at path_mm[{}]", i + 1).into(),
            );
        }
        let angle = sine.atan2(cosine);
        // Half-angle identity avoids loss of precision near a reversal.
        let trim = radius
            * if cosine < 0. {
                (1. - cosine) / sine
            } else {
                sine / (1. + cosine)
            };
        let leg = norm(sub(corner, p[i]));
        let slack = leg - previous_trim - trim;
        let eps = leg * 1e-12;
        if slack < -eps {
            return Err(format!("bend trims exceed segment {i} by {} mm", -slack).into());
        }
        let start = sub(corner, scale(a, trim));
        let straight = if slack > eps {
            stations.push(Station {
                point: start,
                tangent: a,
                turn,
                sag: 0.,
            });
            slack
        } else {
            0.
        };
        straights.push(straight);
        length += straight;
        if radius == 0. {
            break;
        }
        previous_trim = trim;
        let end = add(corner, scale(b, trim));
        let normal = scale(axis, 1. / sine);
        let inward = cross(normal, a);
        let center = add(start, scale(inward, radius));
        let roll = last_normal.map_or(0., |n| dot(a, cross(n, normal)).atan2(dot(n, normal)));
        last_normal = Some(normal);
        let arc = radius * angle;
        bends.push(json!({
            "radiusMm":radius,"angleDeg":angle.to_degrees(),"arcMm":arc,
            "startMm":start,"endMm":end,"centerMm":center,"normal":normal,
            "rollDeg":roll.to_degrees(),"startStationMm":length
        }));
        length += arc;
        let n = budget.chords(radius, angle)?;
        if stations.len() + n > 1024 {
            return Err(
                "tube exceeds 1024 rings, simplify the path or increase tolerance_mm".into(),
            );
        }
        let step = angle / n as f64;
        let sag = 2. * radius * (step / 4.).sin().powi(2);
        if (radius - budget.outer) * (step / 2.).sin() <= budget.rounding {
            return Err("inner bend too tight at float precision, increase the radius".into());
        }
        for j in 1..=n {
            let t = step * j as f64;
            let (s, c) = t.sin_cos();
            let (point, tangent) = if j == n {
                (end, b)
            } else {
                let offset = add(scale(a, s), scale(inward, 2. * (t / 2.).sin().powi(2)));
                (
                    add(start, scale(offset, radius)),
                    add(scale(a, c), scale(inward, s)),
                )
            };
            stations.push(Station {
                point,
                tangent,
                turn: turn + t,
                sag,
            });
        }
        turn += angle;
    }
    if stations.len() > 1024 || 2 * budget.sides * (stations.len() + 2) > 100_000 {
        return Err(
            "tube exceeds ring or vertex limit, simplify the path or increase tolerance_mm".into(),
        );
    }
    clearance(&stations, budget)?;
    Ok(Route {
        stations,
        bends,
        straights,
        length,
    })
}

fn clearance(stations: &[Station], budget: &Budget) -> Result<(), Fault> {
    for (i, first) in stations.windows(2).enumerate() {
        let (a, b) = (first[0], first[1]);
        if norm(sub(b.point, a.point)) <= 2. * budget.rounding {
            return Err("tube stations too close at float precision".into());
        }
        for last in stations.windows(2).skip(i + 2) {
            let (c, d) = (last[0], last[1]);
            // Up to a half-turn, a separating normal section exists between
            // the chords: each turn radius exceeds the section radius and
            // each chord turns <= 15 degrees. Beyond it use conservative
            // capsules, including both arcs' deviation from their chords.
            if d.turn - a.turn <= PI {
                continue;
            }
            let gap = 2. * (budget.outer + budget.rounding) + b.sag + d.sag;
            if crate::collision::segment_gap2(a.point, b.point, c.point, d.point) <= gap * gap {
                return Err("tube may intersect itself, increase clearance between runs".into());
            }
        }
    }
    Ok(())
}
