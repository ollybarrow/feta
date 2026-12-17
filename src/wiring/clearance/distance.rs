//! Squared distances for wire, guide and obstacle clearance.
use crate::{
    collision::bvh::Bounds,
    model::math::{add, cross, dot, scale, sub, V},
};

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
pub(in crate::wiring) fn segment_gap2(a: V, b: V, c: V, d: V) -> f64 {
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
pub(in crate::wiring) fn box_gap2(a: V, b: V, bounds: Bounds) -> f64 {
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
