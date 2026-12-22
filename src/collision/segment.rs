use crate::model::math::{add, cross, dot, scale, sub, V};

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
pub(crate) fn segment_gap2(a: V, b: V, c: V, d: V) -> f64 {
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
