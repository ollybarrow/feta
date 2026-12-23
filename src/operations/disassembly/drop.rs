//! Planar rigid release. All supports are behind the body's swept cylinder
//! before it starts to turn. The only subsequent contact plane is the floor.
use super::Fault;
use crate::collision::bvh::Bounds;
use serde_json::{json, Value};

type Point = [f64; 2];
const G: f64 = 9.81;
const STEP: f64 = 1. / 720.;

// Only extreme YZ points can ever touch an infinite horizontal plane under
// X rotation. Keep the actual binding, slat and bevel geometry at the edges.
fn profile(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    points.dedup();
    let mut hull: Vec<Point> = Vec::new();
    for _ in 0..2 {
        let start = hull.len();
        for &[y, z] in &points {
            while hull.len() > start + 1 {
                let [a, b] = hull[hull.len() - 2];
                let [c, d] = hull[hull.len() - 1];
                if (c - a) * (z - b) > (d - b) * (y - a) {
                    break;
                }
                hull.pop();
            }
            hull.push([y, z]);
        }
        hull.pop();
        points.reverse();
    }
    hull
}

// Required centre height and its angular derivative (contact lever arm).
fn support(hull: &[Point], angle: f64) -> (f64, f64) {
    let (s, c) = angle.sin_cos();
    hull.iter()
        .map(|[y, z]| (z * s - y * c, y * s + z * c))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap()
}

fn impact(hull: &[Point], height: f64, spin: f64) -> f64 {
    let above = |t: f64| height - G * t * t / 2. > support(hull, spin * t).0;
    // The vertical tip speed due to spin is bounded by 1 m/s. After
    // 1/g all vertices descend, so the remaining interval is monotone.
    let mut t = 0.;
    while t < 1. / G && above(t + STEP) {
        t += STEP;
    }
    let mut end = if t < 1. / G {
        t + STEP
    } else {
        (2. * height / G).sqrt().max(t + STEP)
    };
    for _ in 0..48 {
        let mid = (t + end) / 2.;
        if above(mid) {
            t = mid;
        } else {
            end = mid;
        }
    }
    end
}

// A normal impulse couples vertical and angular velocity. Use a uniform
// box inertia per unit mass and a smooth floor (no tangential impulse).
fn landing(hull: &[Point], time: f64, mut spin: f64, inertia: f64) -> Vec<[f64; 3]> {
    let mut angle = spin * time;
    let mut height = support(hull, angle).0;
    let mut velocity = -G * time;
    let mut keys = vec![[time, height, angle]];
    let mut quiet = 0;
    for step in 0..1440 {
        let (floor, arm) = support(hull, angle);
        if height <= floor {
            height = floor;
            let speed = (spin * arm - velocity).max(0.);
            let bounce = if speed > 0.5 { 0.1 } else { 0. };
            let impulse = (1. + bounce) * speed / (1. + arm * arm / inertia);
            velocity += impulse;
            spin -= impulse * arm / inertia;
            spin *= (-5. * STEP).exp();
            if velocity.abs() < 0.04 && spin.abs() * inertia.sqrt() < 0.04 {
                quiet += 1;
            } else {
                quiet = 0;
            }
        } else {
            quiet = 0;
        }
        if step > 0 && step % 12 == 0 {
            keys.push([time + f64::from(step) * STEP, height, angle]);
            if quiet >= 48 {
                break;
            }
        }
        angle += STEP * spin;
        height += STEP * (velocity - G * STEP / 2.);
        velocity -= G * STEP;
    }
    keys
}

pub(super) fn plan(
    points: impl Iterator<Item = [f32; 3]>,
    body: Bounds,
    front: f64,
    reach: f64,
    height: f64,
) -> Result<Value, Fault> {
    let half = |i: usize| (body.high[i] - body.low[i]) / 2.;
    let y = body.low[1] + half(1);
    let z = body.low[2] + half(2);
    let hull = profile(
        points
            .map(|p| [f64::from(p[1]) - y, f64::from(p[2]) - z])
            .collect(),
    );
    if !(3..=4096).contains(&hull.len()) {
        return Err(
            "mount.drop needs a nondegenerate YZ profile with at most 4096 hull vertices".into(),
        );
    }
    let radius = hull.iter().map(|[y, z]| y.hypot(*z)).fold(0., f64::max);
    let out = reach.max(front - z + radius + 0.005);
    let inertia = (half(1).powi(2) + half(2).powi(2)) / 3.;
    // Bound outward tip speed for large objects. The tug supplies the spin,
    // not gravity. No applied torque acts during free flight.
    let spin = 4.5_f64.min(1. / radius);
    let first = impact(&hull, height, spin);
    let keys = landing(&hull, first, spin, inertia);
    Ok(json!({
        "outM":out, "radiusM":radius, "clearanceMm":(z+out-radius-front)*1000.,
        "gravityMps2":G, "spinRadS":spin, "impactS":first,
        "profileYZ":hull, "landingKeys":keys,
        "scope":"Illustrative +X spin about bounds centre, box inertia, smooth floor. Keys [s since launch, centre height above floor in m, radians]. Not a retention or load test."
    }))
}
