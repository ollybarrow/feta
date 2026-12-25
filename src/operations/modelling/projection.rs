//! Project triangle walls onto the plane perpendicular to a bore.
use super::{Mesh, V};
type Point = [f64; 2];

fn cross([x, y]: Point, [u, v]: Point) -> f64 {
    x * v - y * u
}

pub(super) fn edge_squared([x, y]: Point, [u, v]: Point) -> f64 {
    let (dx, dy) = (u - x, v - y);
    let d = dx * dx + dy * dy;
    let t = if d == 0. {
        0.
    } else {
        (-(x * dx + y * dy) / d).clamp(0., 1.)
    };
    (x + t * dx).powi(2) + (y + t * dy).powi(2)
}

// Interior hits obstruct the opening. Edge distances also handle walls
// that project to lines and caps with vertices right on the axis.
fn triangle_squared([a, b, c]: [Point; 3]) -> f64 {
    let sides = [cross(a, b), cross(b, c), cross(c, a)];
    if sides.iter().all(|x| *x > 0.) || sides.iter().all(|x| *x < 0.) {
        return 0.;
    }
    edge_squared(a, b)
        .min(edge_squared(b, c))
        .min(edge_squared(c, a))
}

pub(super) fn open_radius(mesh: &Mesh, center: V, axes: [usize; 3]) -> f64 {
    slab_radius(mesh, center, axes, [f64::NEG_INFINITY, f64::INFINITY])
}

// Include the whole triangle when its axial bounds overlap the slab.
// This gives a conservative lower bound even for sloped surfaces.
pub(super) fn slab_radius(
    mesh: &Mesh,
    center: V,
    [u, v, k]: [usize; 3],
    [lo, hi]: [f64; 2],
) -> f64 {
    let mut best = f64::INFINITY;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let pts = tri.map(|i| mesh.positions[i as usize].map(f64::from));
        if pts.iter().all(|p| p[k] < lo) || pts.iter().all(|p| p[k] > hi) {
            continue;
        }
        best = best.min(triangle_squared(
            pts.map(|p| [p[u] - center[u], p[v] - center[v]]),
        ));
        if best == 0. {
            break;
        }
    }
    best.sqrt()
}

/// Minimum distance to a whole line of bore centres. Endpoints inside a
/// projected triangle and crossings of its edges both block the stroke.
pub(super) fn travel_radius(
    mesh: &Mesh,
    a: V,
    b: V,
    [u, v, k]: [usize; 3],
    [lo, hi]: [f64; 2],
) -> f64 {
    let flat = |p: V| [p[u], p[v], 0.];
    let mut best = f64::INFINITY;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let pts = tri.map(|i| mesh.positions[i as usize].map(f64::from));
        if pts.iter().all(|p| p[k] < lo) || pts.iter().all(|p| p[k] > hi) {
            continue;
        }
        for center in [a, b] {
            if triangle_squared(pts.map(|p| [p[u] - center[u], p[v] - center[v]])) == 0. {
                return 0.;
            }
        }
        for i in 0..3 {
            best = best.min(crate::collision::segment_gap2(
                flat(a),
                flat(b),
                flat(pts[i]),
                flat(pts[(i + 1) % 3]),
            ));
        }
    }
    best.sqrt()
}
