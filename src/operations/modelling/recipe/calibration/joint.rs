//! Bounded damped least squares on reference-to-surface displacement vectors.
//! The search sees only the target residuals, never the acceptance checks.
use super::{Axis, Result};
use crate::operations::physics::linear::Matrix;
use serde_json::{json, Value};

fn rms(r: &[f64]) -> f64 {
    (r.iter().map(|x| x * x).sum::<f64>() / (r.len() / 3) as f64).sqrt()
}

// The Jacobian columns use fractions of the supplied intervals. Freeze
// dimensions that hit a bound and solve again for the remaining motion.
fn step(
    axes: &[Axis],
    start: &[f64],
    residuals: &[f64],
    columns: &[Vec<f64>],
    damping: f64,
) -> Result<Vec<f64>> {
    let n = axes.len();
    let mut normal = Matrix::new(n);
    let mut rhs = vec![0.; n];
    let mut row = vec![(0, 0.); n];
    for (k, &r) in residuals.iter().enumerate() {
        for (i, c) in columns.iter().enumerate() {
            row[i] = (i, c[k]);
            rhs[i] -= c[k] * r;
        }
        normal.add(1., &row);
    }
    for (i, c) in columns.iter().enumerate() {
        let norm = c.iter().map(|v| v * v).sum::<f64>();
        normal.add(damping * norm.max(1e-16), &[(i, 1.)]);
    }
    let mut fixed = vec![None; n];
    let mut next = start.to_vec();
    loop {
        let delta = normal.solve(&rhs, &fixed)?;
        let mut clipped = false;
        for (i, a) in axes.iter().enumerate() {
            if fixed[i].is_some() {
                continue;
            }
            let length = a.max - a.min;
            let proposed = start[i] + delta[i] * length;
            next[i] = proposed.clamp(a.min, a.max);
            if proposed != next[i] {
                fixed[i] = Some((next[i] - start[i]) / length);
                clipped = true;
            }
        }
        if !clipped {
            return Ok(next);
        }
    }
}

pub(super) fn minimize<T>(
    axes: &[Axis],
    initial: &[f64],
    limit: usize,
    mut trial: impl FnMut(&[f64], Option<&T>) -> Result<(Vec<f64>, T)>,
) -> Result<(T, Value)> {
    let (mut residuals, mut best) = trial(initial, None)?;
    let initial_score = rms(&residuals);
    let mut score = initial_score;
    let mut values = initial.to_vec();
    let mut evaluations = 1;

    // Keep the best complete model, including finite-difference probes.
    // Compute all columns about the same point even if a probe improves it.
    while evaluations + axes.len() < limit && score > 1e-7 {
        let start = values.clone();
        let base = residuals.clone();
        let before = score;
        let mut columns = Vec::with_capacity(axes.len());
        for (i, a) in axes.iter().enumerate() {
            let mut x = start.clone();
            let length = a.max - a.min;
            let direction = if a.max - x[i] >= x[i] - a.min {
                1.
            } else {
                -1.
            };
            x[i] += direction * length * 0.001;
            let h = (x[i] - start[i]) / length;
            if h == 0. {
                return Err(format!("fit interval too narrow for {:?}", a.parameter).into());
            }
            let (r, model) = trial(&x, Some(&best))?;
            evaluations += 1;
            columns.push(r.iter().zip(&base).map(|(y, b)| (y - b) / h).collect());
            let error = rms(&r);
            if error < score {
                (score, values, residuals, best) = (error, x, r, model);
            }
        }
        for damping in [0.0001, 0.01, 1., 100.] {
            let x = step(axes, &start, &base, &columns, damping)?;
            if x == start || evaluations == limit {
                break;
            }
            let (r, model) = trial(&x, Some(&best))?;
            evaluations += 1;
            let error = rms(&r);
            if error < score {
                (score, values, residuals, best) = (error, x, r, model);
                break;
            }
        }
        if score >= before || before - score <= before * 1e-9 {
            break;
        }
    }
    let keyed = |v: &[f64]| -> Value {
        axes.iter()
            .zip(v)
            .map(|(a, x)| (a.parameter.clone(), json!(x)))
            .collect()
    };
    Ok((
        best,
        json!({"initial":keyed(initial),"values":keyed(&values),
        "evaluations":evaluations,"initialRmsMm":initial_score,"rmsMm":score}),
    ))
}
