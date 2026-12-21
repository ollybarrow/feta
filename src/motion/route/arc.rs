//! Bounds in rest space for a rigid rotation before the slider offset is applied.
use super::{space::Bounds, V};
use crate::model::math::{add, cross, dot, scale, sub};
use std::{array::from_fn, f64::consts::PI};

#[cfg(test)]
mod tests;

fn corners(bounds: Bounds) -> impl Iterator<Item = V> {
    (0..8).map(move |mask| {
        from_fn(|i| {
            if mask & (1 << i) == 0 {
                bounds.lo[i]
            } else {
                bounds.hi[i]
            }
        })
    })
}

/// Maximum distance from the axis. The norm of the radial component is convex,
/// so its maximum over the box is attained at a corner.
pub(super) fn radius(bounds: Bounds, pivot: V, axis: V) -> f64 {
    corners(bounds)
        .map(|p| {
            let tangent = cross(axis, sub(p, pivot));
            dot(tangent, tangent).sqrt()
        })
        .fold(0., f64::max)
}

/// Enclose every angle on the unwrapped interval between the two hinge keys.
/// Inputs use a unit axis and signed degrees, including multiple revolutions. The caller adds
/// the numerical margin when turning these extents into forbidden offsets.
pub(super) fn swept(bounds: Bounds, pivot: V, axis: V, from: f64, to: f64) -> Bounds {
    if from == 0. && to == 0. {
        return bounds;
    }
    let angles = from.min(to).to_radians()..=from.max(to).to_radians();
    // Check the first periodic copy of each extremum at or after the start.
    let reaches = |phase: f64| {
        let tau = std::f64::consts::TAU;
        angles.contains(&phase)
            || phase + tau * ((angles.start() - phase) / tau).ceil() <= *angles.end()
    };
    let start = angles.start().sin_cos();
    let end = angles.end().sin_cos();
    let mut out = Bounds {
        lo: [f64::INFINITY; 3],
        hi: [f64::NEG_INFINITY; 3],
    };
    // Each projected extremum at a fixed angle occurs at a corner. In
    // Rodrigues form each corner traces centre + u cos(theta) + v sin(theta).
    for p in corners(bounds) {
        let delta = sub(p, pivot);
        let axial = scale(axis, dot(axis, delta));
        let centre = add(pivot, axial);
        let u = sub(delta, axial);
        let v = cross(axis, delta);
        let at = |(sin, cos)| add(centre, add(scale(u, cos), scale(v, sin)));
        out.include(at(start));
        if from == to {
            continue;
        }
        out.include(at(end));
        for i in 0..3 {
            let peak = v[i].atan2(u[i]);
            let trough = if peak > 0. { peak - PI } else { peak + PI };
            let amplitude = u[i].hypot(v[i]);
            if reaches(peak) {
                out.hi[i] = out.hi[i].max(centre[i] + amplitude);
            }
            if reaches(trough) {
                out.lo[i] = out.lo[i].min(centre[i] - amplitude);
            }
        }
    }
    out
}
