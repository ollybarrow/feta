use crate::model::{Ring, Shape};
use std::f64::consts::PI;

// The maximum gap between a circle and each chord is r * (1 - cos(pi/n)).
// Retain cardinal samples and avoid replacing deliberately low-sided polygons.
fn sides(old: usize, radius: f64, chord: f64) -> usize {
    let angle = (1. - chord / radius).clamp(0., 1.).acos();
    let count = ((PI / angle).ceil() as usize).min(old);
    count.next_multiple_of(4).max(8).min(old)
}

fn distance<const N: usize>(p: [f64; N], a: [f64; N], b: [f64; N]) -> f64 {
    let mut len = 0.;
    let mut along = 0.;
    for i in 0..N {
        let delta = b[i] - a[i];
        len += delta * delta;
        along += (p[i] - a[i]) * delta;
    }
    let t = if len == 0. {
        0.
    } else {
        (along / len).clamp(0., 1.)
    };
    (0..N)
        .map(|i| (p[i] - a[i] - t * (b[i] - a[i])).powi(2))
        .sum()
}

// Douglas-Peucker across corresponding paths. A whole row can go only if
// every curve through that row agrees. Cap the span for densely sampled grids.
pub(crate) fn samples<const N: usize>(
    n: usize,
    width: usize,
    tol: f64,
    point: impl Fn(usize, usize) -> [f64; N],
) -> Vec<usize> {
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut pending = vec![(0, n - 1)];
    while let Some((a, b)) = pending.pop() {
        let mut split = None;
        let mut worst = tol * tol;
        if b - a > 64 {
            split = Some((a + b) / 2);
        } else {
            for col in 0..width {
                let (p, q) = (point(a, col), point(b, col));
                for i in a + 1..b {
                    let d = distance(point(i, col), p, q);
                    if d > worst {
                        split = Some(i);
                        worst = d;
                    }
                }
            }
        }
        if let Some(i) = split {
            keep[i] = true;
            pending.extend([(a, i), (i, b)]);
        }
    }
    (0..n).filter(|&i| keep[i]).collect()
}

fn loft(rings: &mut Vec<Ring>, chord: f64) {
    // Parallel transport can rotate asymmetric profiles. Keep their full path.
    if rings.len() < 4
        || rings
            .iter()
            .any(|r| r.radius[0] != r.radius[1] || r.twist != 0.)
    {
        return;
    }
    let radius = rings.iter().map(|r| r.radius[0]).fold(0., f64::max);
    let indices = samples(rings.len(), 1, (chord * 0.6).min(radius * 0.2), |i, _| {
        let r = &rings[i];
        [r.center[0], r.center[1], r.center[2], r.radius[0]]
    });
    // Preserve the end tangents for mounted tubes and their end caps.
    *rings = rings
        .iter()
        .enumerate()
        .filter(|(i, _)| *i == 1 || i + 2 == rings.len() || indices.binary_search(i).is_ok())
        .map(|(_, r)| r.clone())
        .collect();
}

pub(super) fn reduce(shape: &mut Shape, chord: f64) {
    match shape {
        Shape::RadialPattern(pattern) => reduce(&mut pattern.shape, chord),
        Shape::Ellipsoid {
            radii, segments, ..
        } => {
            let radius = radii.iter().copied().fold(0., f64::max);
            *segments = Some(sides(segments.unwrap_or(16), radius, chord));
        }
        Shape::Lathe(spec) => {
            let p = &spec.profile;
            let radius = p.iter().map(|r| r[1]).fold(0., f64::max);
            spec.segments = sides(spec.segments, radius, chord);
            if p.len() > 6 {
                let indices = samples(p.len(), 1, (chord * 0.55).min(radius * 0.03), |i, _| p[i]);
                if indices.len() >= 4 {
                    spec.profile = indices.iter().map(|&i| p[i]).collect();
                }
            }
        }
        Shape::Loft { rings, segments } => {
            let radius = rings.iter().flat_map(|r| r.radius).fold(0., f64::max);
            *segments = Some(sides(segments.unwrap_or(16), radius, chord));
            loft(rings, chord);
        }
        Shape::SectionLoft(spec) => {
            let grid = &spec.sections;
            let (rows, cols) = (grid.len(), grid[0].len());
            let stations = samples(rows, cols, chord * 0.5, |i, j| grid[i][j]);
            let columns = samples(cols + 1, rows, chord * 0.5, |i, j| grid[j][i % cols]);
            if columns.len() >= 9 {
                spec.sections = stations
                    .iter()
                    .map(|&i| {
                        columns[..columns.len() - 1]
                            .iter()
                            .map(|&j| grid[i][j])
                            .collect()
                    })
                    .collect();
            }
        }
        Shape::SplineSurface(surface) => surface.tolerance = surface.tolerance.max(chord),
        Shape::Mesh(mesh) => super::indexed::reduce(mesh, chord),
        Shape::MeshBuffer(_)
        | Shape::ProfileExtrusion(_)
        | Shape::SplinePanel { .. }
        | Shape::Box { .. } => (),
    }
}
