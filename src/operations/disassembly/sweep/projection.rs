use super::{Bounds, MINUS, PLUS};
use crate::model::math::{cross, dot, sub, V};

pub(super) fn project(v: V, axis: usize) -> V {
    [v[(axis + 1) % 3], v[(axis + 2) % 3], v[axis]]
}

pub(super) fn contact(a: Bounds, b: Bounds) -> V {
    // Four f32 relative spacings on each world axis, including the size of
    // parts centred on the origin and the coordinate magnitude far from it.
    std::array::from_fn(|i| {
        let scale = |v: Bounds| {
            (v.high[i] - v.low[i])
                .max(v.low[i].abs())
                .max(v.high[i].abs())
        };
        4. * f64::from(f32::EPSILON) * scale(a).max(scale(b))
    })
}

pub(super) fn candidates(a: Bounds, b: Bounds, axis: usize, eps: V) -> u8 {
    for i in [(axis + 1) % 3, (axis + 2) % 3] {
        if a.high[i].min(b.high[i]) - a.low[i].max(b.low[i]) <= eps[i] {
            return 0;
        }
    }
    let mut possible = 0;
    if b.high[axis] - a.low[axis] > eps[axis] {
        possible |= PLUS;
    }
    if a.high[axis] - b.low[axis] > eps[axis] {
        possible |= MINUS;
    }
    possible
}

fn area(u: V, v: V) -> f64 {
    let (p, q) = (u[0] * v[1], u[1] * v[0]);
    let det = p - q;
    if det.abs() <= 8. * f64::EPSILON * (p.abs() + q.abs()) {
        0.
    } else {
        det
    }
}

fn orient(t: &mut [V; 3]) -> bool {
    let d = area(sub(t[1], t[0]), sub(t[2], t[0]));
    if d < 0. {
        t.swap(1, 2);
    }
    d != 0.
}

// A projected edge separates the open interiors when all opposite vertices
// are outside or on it. Keep raw signs for subsequent intersection tests.
fn sides(a: [V; 3], b: [V; 3], tol: V) -> Option<[[f64; 3]; 3]> {
    let mut side = [[0.; 3]; 3];
    for i in 0..3 {
        let edge = sub(a[(i + 1) % 3], a[i]);
        side[i] = b.map(|v| area(edge, sub(v, a[i])));
        let margin = edge[0].abs() * tol[1] + edge[1].abs() * tol[0];
        if !side[i].iter().any(|&x| x > margin) {
            return None;
        }
    }
    Some(side)
}

// For a projected intersection, depth difference equals dot(n,d)/n.z.
// Compare the numerator directly to avoid division at grazing angles.
fn depth(u: V, v: V, d: V, tol: V) -> u8 {
    let normal = cross(u, v);
    let margin = dot(normal.map(f64::abs), tol);
    let distance = dot(normal, d) * normal[2].signum();
    if distance > margin {
        PLUS
    } else if distance < -margin {
        MINUS
    } else {
        0
    }
}

pub(super) fn directions(mut a: [V; 3], mut b: [V; 3], tol: V) -> u8 {
    if !orient(&mut a) || !orient(&mut b) {
        return 0;
    }
    let (Some(ab), Some(ba)) = (sides(a, b, tol), sides(b, a, tol)) else {
        return 0;
    };
    // Depth difference is affine on the convex overlap polygon. Its extrema
    // occur at contained vertices (including boundaries) or strict crossings.
    // Collinear edges need no extra case: their endpoints are vertices.
    let mut found = 0;
    for i in 0..3 {
        if ab.iter().all(|row| row[i] >= 0.) {
            found |= depth(sub(a[1], a[0]), sub(a[2], a[0]), sub(b[i], a[0]), tol);
        }
        if ba.iter().all(|row| row[i] >= 0.) {
            found |= depth(sub(b[1], b[0]), sub(b[2], b[0]), sub(b[0], a[i]), tol);
        }
    }
    let crosses = |x: f64, y: f64| (x > 0. && y < 0.) || (x < 0. && y > 0.);
    for i in 0..3 {
        let ii = (i + 1) % 3;
        for j in 0..3 {
            let jj = (j + 1) % 3;
            if crosses(ab[i][j], ab[i][jj]) && crosses(ba[j][i], ba[j][ii]) {
                found |= depth(sub(a[ii], a[i]), sub(b[jj], b[j]), sub(b[j], a[i]), tol);
            }
        }
    }
    found
}
