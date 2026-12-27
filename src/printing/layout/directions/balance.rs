//! A curved shell can rest on several distant edges with no triangle
//! parallel to the bed. Find supporting planes through those contacts.
use super::V;
use crate::model::math::{add, cross, dot, scale, sub, unit};

fn center(points: &[V], indices: &[u32]) -> Option<V> {
    let origin = points[0];
    let mut volume = 0.;
    let mut moment = [0.; 3];
    for face in indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| sub(points[i as usize], origin));
        let weight = dot(a, cross(b, c));
        volume += weight;
        moment = add(moment, scale(add(add(a, b), c), weight));
    }
    (volume > 0.).then(|| add(origin, scale(moment, 0.25 / volume)))
}

// Intersect the ray from the mass centre along -up with the lower
// convex envelope. Start with a triangle above the centred part, then
// pivot one corner at a time to the vertex furthest below the plane.
// Each replacement keeps the projected origin inside the triangle.
fn support(points: &[V], up: V, radius: f64) -> Option<V> {
    let [x, y, _] = super::super::footprint::frame(up);
    let mut corners = [add(y, x), sub(y, x), scale(y, -1.)].map(|v| scale(add(up, v), 4. * radius));
    for _ in 0..32 {
        let [a, b, c] = corners;
        let n = unit(cross(sub(b, a), sub(c, a)))?;
        let mut low = f64::INFINITY;
        let mut p = points[0];
        for &q in points {
            let h = dot(q, n);
            if h < low {
                low = h;
                p = q;
            }
        }
        if low >= dot(a, n) - radius * 1e-10 {
            return Some(n);
        }
        let side = corners.map(|v| dot(cross(v, p), up));
        let i = (0..3).find(|&i| {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            side[k] >= 0.
                && side[j] <= 0.
                && dot(cross(sub(corners[j], p), sub(corners[k], p)), up) > 0.
        })?;
        corners[i] = p;
    }
    None
}

pub(super) fn normals(points: &[V], indices: &[u32]) -> Vec<V> {
    let mut result = Vec::new();
    let Some(origin) = center(points, indices) else {
        return result;
    };
    let local: Vec<_> = points.iter().map(|&p| sub(p, origin)).collect();
    let radius = local.iter().map(|&p| dot(p, p)).fold(0., f64::max).sqrt();
    // Large meshes get fewer refinement passes. These are candidates
    // only, subject to identical slice, balance and bed checks.
    let passes = (50_000 / points.len()).clamp(1, 4);
    for mut up in super::AXES {
        for _ in 0..passes {
            let Some(next) = support(&local, up, radius) else {
                break;
            };
            if result.iter().any(|&prior| dot(prior, next) > 1. - 1e-12) {
                break;
            }
            result.push(next);
            up = next;
        }
    }
    result
}
