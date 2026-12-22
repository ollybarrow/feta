use super::{precision::Budget, topology, Fault, P};
use crate::operations::construction::Fillet;

pub(super) struct Section {
    pub points: Vec<P>,
    pub closed: bool,
    pub error: f64,
}

fn trims(p: &[P], radii: &[f64]) -> Result<Vec<Fillet>, Fault> {
    let n = p.len();
    (0..n)
        .map(|i| {
            if radii[i] == 0. {
                Ok(Fillet {
                    start: p[i],
                    end: p[i],
                    center: p[i],
                    trim: 0.,
                    sweep_deg: 0.,
                })
            } else {
                Fillet::new(p[(i + n - 1) % n], p[i], p[(i + 1) % n], radii[i]).map_err(|mut e| {
                    e.message = format!("fillets_mm[{i}]: {}", e.message);
                    e
                })
            }
        })
        .collect()
}

fn touching(p: &[P], corners: &[Fillet]) -> Result<Vec<bool>, Fault> {
    let n = p.len();
    (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            let len = (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]);
            let free = len - corners[i].trim - corners[j].trim;
            let eps = len * 1e-13;
            if free < -eps {
                return Err(format!("fillet trims overlap on edge {i} to {j}").into());
            }
            Ok(free <= eps)
        })
        .collect()
}

fn sample(f: &Fillet, fraction: f64) -> P {
    let [x, y] = [f.start[0] - f.center[0], f.start[1] - f.center[1]];
    let (s, c) = (fraction * f.sweep_deg.to_radians()).sin_cos();
    [f.center[0] + x * c - y * s, f.center[1] + x * s + y * c]
}

pub(super) fn build(p: &[P], radii: &[f64], budget: &Budget) -> Result<Section, Fault> {
    let n = p.len();
    let closed = p[0][1] != 0.;
    for (i, &[_, r]) in p.iter().enumerate() {
        let pole = !closed && (i == 0 || i + 1 == n);
        if pole != (r == 0.) || (pole && radii[i] != 0.) {
            return Err(
                "only the two endpoints together may touch the axis, with zero fillet radii".into(),
            );
        }
    }
    let original = topology::check(p, &[])?;
    let mut corners = trims(p, radii)?;
    let shared = touching(p, &corners)?;
    // A full trim can consume an edge to a sharp corner. Retain the
    // original endpoint exactly, especially the zero radius of a pole.
    for i in 0..n {
        let j = (i + 1) % n;
        if shared[i] && radii[j] == 0. {
            corners[i].end = p[j];
        }
        if shared[i] && radii[i] == 0. {
            corners[j].start = p[i];
        }
    }
    let mut points = Vec::new();
    let mut errors = Vec::new();
    for (i, f) in corners.iter().enumerate() {
        if i == 0 || !shared[i - 1] {
            points.push(f.start);
            errors.push(0.);
        }
        if radii[i] > 0. {
            let (count, gap) = budget.sample(radii[i], f.sweep_deg.to_radians())?;
            for k in 1..=count {
                points.push(if k == count {
                    f.end
                } else {
                    sample(f, k as f64 / count as f64)
                });
                errors.push(gap);
            }
        }
        if points.len() > 1024 + usize::from(shared[n - 1]) {
            return Err(
                "more than 1024 profile points, increase tolerance_mm or simplify the section"
                    .into(),
            );
        }
    }
    if shared[n - 1] {
        points.pop();
        errors[0] = errors.pop().unwrap();
    }
    let area = topology::check(&points, &errors)?;
    if area.signum() != original.signum() {
        return Err("fillets reversed the section".into());
    }
    // Native lathe normals face out for a clockwise section.
    if area > 0. {
        points.reverse();
    }
    Ok(Section {
        points,
        closed,
        error: errors.into_iter().fold(0., f64::max),
    })
}
