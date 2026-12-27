//! Adapt the source construction curves before spending triangles on a mesh.
use crate::model::{self, Mesh, Part, Shape};
use crate::simplify::curves::samples;
use std::f64::consts::PI;

// Subdivide until the sagitta fits. Sample the cardinal points on larger arcs.
fn sides(old: usize, r: f64, tol: f64) -> usize {
    let step = (1. - tol / r).clamp(0., 1.).acos();
    let needed = ((PI / step).ceil() as usize).min(old);
    let count = if needed >= 10 {
        needed.next_multiple_of(4)
    } else {
        needed.next_multiple_of(2)
    };
    count.max(4).min(old)
}

fn adjust(shape: &mut Shape, tol: f64) {
    match shape {
        Shape::RadialPattern(p) => adjust(&mut p.shape, tol),
        Shape::Lathe(l) => {
            let p = &l.profile;
            let r = p.iter().map(|pt| pt[1]).fold(0., f64::max);
            l.segments = sides(l.segments, r, tol);
            let n = p.len();
            // Evaluate the closing edge for a loop and remember the seam.
            let mut sel = samples(
                n + usize::from(l.closed),
                1,
                (tol * 0.86).min(r * 0.35),
                |i, _| p[i % n],
            );
            if l.closed {
                sel.pop();
            }
            // Keep extrema on the axis, the outer silhouette and the bore.
            for k in 0..2 {
                for sign in [-1., 1.] {
                    let peak = p.iter().map(|x| x[k] * sign).fold(f64::MIN, f64::max);
                    if !sel.iter().any(|&i| p[i][k] * sign == peak) {
                        sel.push(p.iter().position(|x| x[k] * sign == peak).unwrap());
                    }
                }
            }
            // Keep both ends of long cylindrical runs. A taper caused by
            // collapsing one end can detach the sleeve around it.
            for (i, edge) in p.windows(2).enumerate() {
                if edge[0][1] == edge[1][1] && (edge[1][0] - edge[0][0]).abs() > r {
                    sel.extend([i, i + 1]);
                }
            }
            sel.sort_unstable();
            sel.dedup();
            if sel.len() >= 3 && !(sel.len() == 3 && p[0][1] == 0. && p[n - 1][1] == 0.) {
                l.profile = sel.iter().map(|&i| p[i]).collect();
            }
        }
        Shape::Ellipsoid {
            radii, segments, ..
        } => {
            let r = radii.iter().copied().fold(0., f64::max);
            *segments = Some(sides(segments.unwrap_or(16), r, tol));
        }
        Shape::Loft { rings, segments } => {
            let r = rings.iter().flat_map(|x| x.radius).fold(0., f64::max);
            *segments = Some(sides(segments.unwrap_or(16), r, tol));
            // Test actual profile motion, including radii and twist. Keep both
            // ends and reject shortcuts that change the path direction too far.
            let sel = samples(rings.len(), 1, tol.min(r * 1.5), |i, _| {
                let x = &rings[i];
                [
                    x.center[0],
                    x.center[1],
                    x.center[2],
                    x.radius[0],
                    x.radius[1],
                    r * x.twist.to_radians(),
                ]
            });
            *rings = rings
                .iter()
                .enumerate()
                .filter(|(i, _)| *i == 1 || *i + 2 == rings.len() || sel.binary_search(i).is_ok())
                .map(|(_, x)| x.clone())
                .collect();
        }
        Shape::SectionLoft(l) => {
            let a = &l.sections;
            let (n, m) = (a.len(), a[0].len());
            let rows = samples(n, m, tol * 0.55, |i, j| a[i][j]);
            let cols = samples(m + 1, n, tol * 0.55, |i, j| a[j][i % m]);
            if cols.len() >= 5 {
                l.sections = rows
                    .iter()
                    .map(|&i| cols[..cols.len() - 1].iter().map(|&j| a[i][j]).collect())
                    .collect();
            }
        }
        Shape::SplineSurface(surface) => surface.tolerance = surface.tolerance.max(tol),
        // Keep through-hole and outer contours at their shared design tolerance.
        Shape::ProfileExtrusion(_) | Shape::SplinePanel { .. } => (),
        Shape::Mesh(_) | Shape::MeshBuffer(_) | Shape::Box { .. } => (),
    }
}

pub(super) fn sample(part: &Part, high: &Mesh, tol: f32) -> Mesh {
    if matches!(
        part.shape,
        Shape::Mesh(_) | Shape::MeshBuffer(_) | Shape::Box { .. }
    ) {
        return high.clone();
    }
    let mut next = part.clone();
    adjust(&mut next.shape, tol.into());
    if next.shape != part.shape {
        if let Ok(mut low) = model::generate(&next) {
            if low.indices.len() < high.indices.len() {
                if matches!(next.shape, Shape::SectionLoft(_)) {
                    // Retained section corners share exact positions with the
                    // original mesh. Transfer smooth shading without mixing caps.
                    let key = |p: &[f32; 3]| p.map(f32::to_bits);
                    let mut source = std::collections::HashMap::new();
                    for (i, p) in high.positions.iter().enumerate() {
                        source.entry(key(p)).or_insert(i);
                    }
                    for (p, n) in low.positions.iter().zip(&mut low.normals) {
                        if let Some(&i) = source.get(&key(p)) {
                            let orig = high.normals[i];
                            if (0..3).map(|k| orig[k] * n[k]).sum::<f32>() > 0.8 {
                                *n = orig;
                            }
                        }
                    }
                }
                super::stations::transfer(&part.shape, &next.shape, high, &mut low);
                return low;
            }
        }
    }
    high.clone()
}
