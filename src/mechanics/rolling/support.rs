use super::Wheel;
use crate::model::{math::*, Mesh};

pub(super) fn diagonal(ms: &[Mesh]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in ms.iter().flat_map(|m| &m.positions) {
        for i in 0..3 {
            let v = f64::from(p[i]);
            if !v.is_finite() {
                return 0.;
            }
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
    }
    let d = sub(hi, lo);
    dot(d, d).sqrt()
}

// Is there a possible common tangent plane behind both wheels with
// essentially the whole vehicle on one side? No hardcoded world up vector.
fn free(ms: &[Mesh], a: &Wheel, dir: V) -> bool {
    let floor = dot(a.center, dir) + a.radius * 1.085;
    ms.iter().all(|m| {
        m.positions
            .iter()
            .step_by((m.positions.len() / 128).max(1))
            .all(|v| dot(v.map(f64::from), dir) <= floor)
    })
}

fn pair(ms: &[Mesh], a: &Wheel, b: &Wheel) -> bool {
    let r = a.radius.max(b.radius);
    if dot(a.axis, b.axis).abs() < 0.96 || a.radius.min(b.radius) < 0.6 * r {
        return false;
    }
    let d = sub(b.center, a.center);
    let t = dot(d, a.axis);
    let tangent = sub(d, scale(a.axis, t));
    let span = dot(tangent, tangent).sqrt();
    if span < 0.10 * r
        && t.abs() > 0.7 * r
        && t.abs() < 15. * r
        && (a.radius - b.radius).abs() < 0.06 * r
    {
        // Coaxial cart wheels admit many support directions.
        let ref_axis = if a.axis[1].abs() < 0.8 {
            [0., 1., 0.]
        } else {
            [1., 0., 0.]
        };
        let u = unit(cross(a.axis, ref_axis)).unwrap();
        let v = cross(a.axis, u);
        return (0..24).any(|i| {
            let (s, c) = (std::f64::consts::TAU * i as f64 / 24.).sin_cos();
            free(ms, a, add(scale(u, c), scale(v, s)))
        });
    }
    if span < (a.radius + b.radius) * 0.995 || span > 18. * r || t.abs() > 0.45 * r {
        return false;
    }
    let dir = scale(tangent, 1. / span);
    let normal = cross(a.axis, dir);
    let slope = (a.radius - b.radius) / span;
    let offset = scale(normal, (1. - slope * slope).sqrt());
    let along = scale(dir, slope);
    free(ms, a, add(along, offset)) || free(ms, a, sub(along, offset))
}

pub(super) fn accepted(ms: &[Mesh], candidates: &[Wheel]) -> Vec<bool> {
    let mut result = vec![false; candidates.len()];
    let mut min_radius = 0.;
    for (i, a) in candidates.iter().enumerate() {
        if a.radius < min_radius {
            break;
        }
        for (j, b) in candidates.iter().enumerate().skip(i + 1) {
            if b.radius < a.radius * 0.6 {
                break;
            }
            if !(result[i] && result[j]) && pair(ms, a, b) {
                result[i] = true;
                result[j] = true;
                min_radius = min_radius.max(a.radius * 0.45);
            }
        }
    }
    result
}
