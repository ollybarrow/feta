//! Squared distances for obstacle clearance.
use crate::{
    collision::bvh::Bounds,
    model::math::{add, dot, scale, sub, V},
};

fn norm2(v: V) -> f64 {
    dot(v, v)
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
