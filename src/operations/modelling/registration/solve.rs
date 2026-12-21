//! Horn's absolute orientation fit with a fixed unit scale.
use super::{Pair, V};
use crate::model::math::{add, cross, dot, scale, sub};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    pub rotation: [V; 3],
    pub translation: V,
}

impl Pose {
    pub fn point(&self, p: V) -> V {
        add(self.rotation.map(|row| dot(row, p)), self.translation)
    }
}

// Compensate long sums of offsets and of cross-products of either sign.
#[derive(Default)]
struct Sum {
    value: V,
    correction: V,
}

impl Sum {
    fn push(&mut self, term: V) {
        let y = sub(term, self.correction);
        let next = add(self.value, y);
        self.correction = sub(sub(next, self.value), y);
        self.value = next;
    }
}

// Work relative to one landmark to retain small differences far from zero.
// Independent normalization only multiplies the entire covariance by a
// positive constant. It does not introduce scale into the fitted pose.
fn center(points: &mut [V], side: &str) -> Result<V, String> {
    let first = points[0];
    let mut sum = Sum::default();
    for p in &mut *points {
        *p = sub(*p, first);
        sum.push(*p);
    }
    let mean = scale(sum.value, 1. / points.len() as f64);
    let mut radius = 0_f64;
    for p in &mut *points {
        *p = sub(*p, mean);
        radius = radius.max(p[0].hypot(p[1]).hypot(p[2]));
    }
    if !radius.is_normal() {
        return Err(format!(
            "{side} landmarks coincide or have no measurable spread"
        ));
    }
    let mut longest = [0.; 3];
    for p in &mut *points {
        *p = p.map(|x| x / radius);
        if dot(*p, *p) > dot(longest, longest) {
            longest = *p;
        }
    }
    if points.iter().all(|&p| {
        let n = cross(p, longest);
        dot(n, n) <= 1e-12
    }) {
        return Err(format!(
            "{side} landmarks are collinear or nearly collinear"
        ));
    }
    Ok(add(first, mean))
}

type Quaternion = [f64; 4];

// Cyclic Jacobi sweeps find the largest algebraic eigenvalue even for
// planar data, where power iteration may alternate between two modes.
fn dominant(mut m: [Quaternion; 4], energy: f64) -> Result<Quaternion, String> {
    let mut axes = [[0.; 4]; 4];
    for (i, row) in axes.iter_mut().enumerate() {
        row[i] = 1.;
    }
    let mut converged = false;
    for _ in 0..20 {
        converged = true;
        for (i, j) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
            if m[i][j].abs() <= f64::EPSILON * energy {
                continue;
            }
            converged = false;
            let x = 2. * m[i][j];
            let d = m[j][j] - m[i][i];
            let tangent = x / (d + d.hypot(x).copysign(d));
            let c = 1. / tangent.hypot(1.);
            let s = c * tangent;
            let rotate = |a: f64, b: f64| (c * a - s * b, s * a + c * b);
            for row in m.iter_mut().chain(axes.iter_mut()) {
                (row[i], row[j]) = rotate(row[i], row[j]);
            }
            for k in 0..4 {
                (m[i][k], m[j][k]) = rotate(m[i][k], m[j][k]);
            }
            m[i][j] = 0.;
            m[j][i] = 0.;
        }
        if converged {
            break;
        }
    }
    if !converged {
        return Err("landmark rotation did not converge".into());
    }
    let mut order = [0, 1, 2, 3];
    order.sort_by(|&i, &j| m[j][j].total_cmp(&m[i][i]));
    let [i, j, _, _] = order;
    if m[i][i] - m[j][j] <= 1e-12 * energy {
        return Err("landmark pairs do not determine a unique stable rotation".into());
    }
    let q = axes.map(|row| row[i]);
    let norm = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    Ok(q.map(|x| x / norm))
}

fn rotation([w, x, y, z]: Quaternion) -> [V; 3] {
    let rows = [
        [
            1. - 2. * (y * y + z * z),
            2. * (x * y - w * z),
            2. * (x * z + w * y),
        ],
        [
            2. * (x * y + w * z),
            1. - 2. * (x * x + z * z),
            2. * (y * z - w * x),
        ],
        [
            2. * (x * z - w * y),
            2. * (y * z + w * x),
            1. - 2. * (x * x + y * y),
        ],
    ];
    // Snap only whole signed axis permutations to preserve native shapes.
    if rows
        .iter()
        .flatten()
        .all(|v| (v - v.round()).abs() <= 16. * f64::EPSILON)
    {
        rows.map(|r| r.map(f64::round))
    } else {
        rows
    }
}

pub(super) fn solve(pairs: &[Pair]) -> Result<Pose, String> {
    if pairs.len() < 3 {
        return Err("at least three landmark pairs are required".into());
    }
    let (mut source, mut target): (Vec<_>, Vec<_>) =
        pairs.iter().map(|p| (p.source, p.target)).unzip();
    let from = center(&mut source, "source")?;
    let to = center(&mut target, "target")?;
    let mut covariance: [Sum; 3] = Default::default();
    let (mut aa, mut bb) = (0., 0.);
    for (a, b) in source.into_iter().zip(target) {
        aa += dot(a, a);
        bb += dot(b, b);
        for (row, weight) in covariance.iter_mut().zip(a) {
            row.push(scale(b, weight));
        }
    }
    let [[a, b, c], [d, e, f], [g, h, i]] = covariance.map(|row| row.value);
    let horn = [
        [a + e + i, f - h, g - c, b - d],
        [f - h, a - e - i, b + d, g + c],
        [g - c, b + d, e - a - i, f + h],
        [b - d, g + c, f + h, i - a - e],
    ];
    let rotation = rotation(dominant(horn, (aa * bb).sqrt())?);
    let translation = sub(to, rotation.map(|row| dot(row, from)));
    Ok(Pose {
        rotation,
        translation,
    })
}
