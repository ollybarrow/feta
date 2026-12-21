use super::{Axes, SplineSurface};
use crate::model::math::{add, cross, dot, scale, sub, unit, V};

pub(super) type Patch = [[V; 4]; 4];
pub(super) type Patches = Vec<Vec<Patch>>;

pub(super) fn length(p: V) -> f64 {
    dot(p, p).sqrt()
}

// Differentiate a local Lagrange interpolant at the sample itself. A shared
// derivative per knot gives C1 joins, including on nonuniform sample axes.
fn curves(points: &[V], axis: &[f64]) -> Vec<[V; 4]> {
    let n = points.len();
    let width = n.min(4);
    let tangent = |i: usize| {
        let start = i.saturating_sub(1).min(n - width);
        let stencil = start..start + width;
        let mut d = [0.; 3];
        for j in stencil.clone().filter(|&j| j != i) {
            let mut w = 1. / (axis[j] - axis[i]);
            for k in stencil.clone().filter(|&k| k != i && k != j) {
                w *= (axis[i] - axis[k]) / (axis[j] - axis[k]);
            }
            d = add(d, scale(sub(points[j], points[i]), w));
        }
        d
    };
    let d: Vec<_> = (0..n).map(tangent).collect();
    (0..n - 1)
        .map(|i| {
            let h = (axis[i + 1] - axis[i]) / 3.;
            [
                points[i],
                add(points[i], scale(d[i], h)),
                sub(points[i + 1], scale(d[i + 1], h)),
                points[i + 1],
            ]
        })
        .collect()
}

pub(super) fn patches(spec: &SplineSurface, axes: &Axes) -> Patches {
    let rows: Vec<_> = spec.grid.iter().map(|p| curves(p, &axes.u)).collect();
    let mut output = vec![vec![[[[0.; 3]; 4]; 4]; axes.u.len() - 1]; axes.v.len() - 1];
    for col in 0..axes.u.len() - 1 {
        for k in 0..4 {
            let column: Vec<_> = rows.iter().map(|row| row[col][k]).collect();
            for (row, points) in curves(&column, &axes.v).into_iter().enumerate() {
                for (line, point) in output[row][col].iter_mut().zip(points) {
                    line[k] = point;
                }
            }
        }
    }
    output
}

fn basis(t: f64) -> [f64; 4] {
    let s = 1. - t;
    [s * s * s, 3. * s * s * t, 3. * s * t * t, t * t * t]
}

fn sum(points: &[V], weights: &[f64]) -> V {
    points
        .iter()
        .zip(weights)
        .fold([0.; 3], |p, (&q, &w)| add(p, scale(q, w)))
}

pub(super) fn point(p: &Patch, u: f64, v: f64) -> V {
    let a = basis(u);
    sum(&p.map(|row| sum(&row, &a)), &basis(v))
}

fn tangent(p: &[V; 4], t: f64) -> V {
    let s = 1. - t;
    let diff = [sub(p[1], p[0]), sub(p[2], p[1]), sub(p[3], p[2])];
    sum(&diff, &[s * s, 2. * s * t, t * t])
}

pub(super) fn normal(p: &Patch, u: f64, v: f64) -> Option<V> {
    let du = sum(&p.map(|row| tangent(&row, u)), &basis(v));
    let dv = sum(
        &std::array::from_fn::<_, 4, _>(|k| tangent(&p.map(|row| row[k]), v)),
        &basis(u),
    );
    unit(cross(du, dv))
}
