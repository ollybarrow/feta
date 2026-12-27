//! Choose a small, fitting rectangle for the projected part. The packer
//! may quarter-turn this footprint without changing the first layer.
use super::{directions::Direction, section, Pose, Settings, V};
use crate::model::math::{add, cross, dot, scale, unit};

pub(super) fn frame(up: V) -> [V; 3] {
    let axis = if up[0].abs() < 0.9 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    let back = unit(cross(up, axis)).unwrap();
    [cross(back, up), back, up]
}

fn span(poly: &[[f64; 2]], [x, y]: [f64; 2]) -> [f64; 2] {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &[a, b] in poly {
        let value = x * a + y * b;
        lo = lo.min(value);
        hi = hi.max(value);
    }
    [lo, hi]
}

pub(super) fn fit(points: &[V], d: &Direction, opts: &Settings, tol: f64) -> Vec<Pose> {
    let poly = section::hull(points.iter().map(|&[x, y, _]| [x, y]).collect());
    if poly.len() < 3 {
        return vec![];
    }
    let [a, b, _] = frame(d.up);
    let mut result = vec![];
    let mut best = f64::INFINITY;
    // Bound the search even on a finely tessellated circle.
    let edges = poly
        .iter()
        .zip(poly.iter().cycle().skip(1))
        .step_by(poly.len().div_ceil(128))
        .map(|(p, q)| [q[0] - p[0], q[1] - p[1]]);
    for [x, y] in std::iter::once([1., 0.]).chain(edges) {
        let length = x.hypot(y);
        let (x, y) = (x / length, y / length);
        let [l, r] = span(&poly, [x, y]);
        let [f, t] = span(&poly, [-y, x]);
        let area = (r - l) * (t - f);
        if area >= best {
            continue;
        }
        let u = add(scale(a, x), scale(b, y));
        let v = cross(d.up, u);
        for turn in [false, true] {
            let (width, depth, min, frame) = if turn {
                (t - f, r - l, [-t, l, d.bed], [scale(v, -1.), u, d.up])
            } else {
                (r - l, t - f, [l, f, d.bed], [u, v, d.up])
            };
            if width + 2. * opts.margin_mm > opts.bed_mm[0] + tol
                || depth + 2. * opts.margin_mm > opts.bed_mm[1] + tol
            {
                continue;
            }
            if area < best {
                best = area;
                result.clear();
            }
            result.push(Pose {
                up: "custom",
                turn,
                min: scale(min, 0.001),
                size: [width, depth, d.height],
                overhang: d.overhang,
                contact: d.contact,
                frame: Some(frame),
            });
        }
    }
    result
}

pub(super) fn rotate(frame: [V; 3], p: V) -> V {
    frame.map(|r| dot(r, p))
}
