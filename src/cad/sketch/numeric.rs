//! Local least-squares solve for sketch coordinates in millimetres.
//! Residuals are distances in mm or wrapped angles in radians.
mod linear;

use super::rules::Rules;
use linear::{anchors, scale_rows, step, triangularize};

pub(super) const TOLERANCE: f64 = 1e-8;
const MAX_ITERATIONS: usize = 64;

pub(super) struct Solution {
    pub x: Vec<f64>,
    pub residuals: Vec<f64>,
    pub iterations: usize,
    pub rank: usize,
}

fn cost(residuals: &[f64]) -> f64 {
    residuals.iter().map(|v| v * v).sum()
}

pub(super) fn solve(seed: Vec<f64>, rules: &Rules) -> Result<Solution, String> {
    if seed.len() > 128 || !seed.iter().all(|v| v.is_finite()) {
        return Err("sketch needs at most 128 finite coordinates".into());
    }
    let mut x = seed;
    let mut residuals = rules.evaluate(&x)?;
    let count = residuals.len();
    let error = cost(&residuals);
    if count > 512 || !error.is_finite() {
        return Err("sketch needs at most 512 finite residuals of supported magnitude".into());
    }
    let sample = |point: &[f64]| {
        if !point.iter().all(|v| v.is_finite()) {
            return Err("non-finite trial sketch".to_owned());
        }
        let r = rules.evaluate(point)?;
        if r.len() != count || !cost(&r).is_finite() {
            return Err("inconsistent or non-finite sketch residuals".into());
        }
        Ok(r)
    };
    let mut damping: f64 = 1e-4;
    let mut iterations = 0;
    let mut best = (error, x.clone(), residuals.clone());
    while iterations < MAX_ITERATIONS && residuals.iter().any(|r| r.abs() > TOLERANCE) {
        let mut j = rules.jacobian(&x)?;
        let fixed = anchors(&j, x.len());
        let scales = scale_rows(&mut j, &fixed);
        let scaled = |r: &[f64]| {
            r.iter()
                .zip(&scales)
                .map(|(v, s)| v / s)
                .collect::<Vec<_>>()
        };
        let current = scaled(&residuals);
        let error = cost(&current);
        if !error.is_finite() {
            return Err("non-finite scaled sketch residuals".into());
        }
        let mut next = None;
        for _ in 0..14 {
            let candidate = step(&j, &current, &x, damping);
            if let Ok(r) = sample(&candidate) {
                if cost(&scaled(&r)) < error {
                    next = Some((candidate, r));
                    damping = (damping * 0.1).max(1e-14);
                    break;
                }
            }
            damping *= 10.;
        }

        // At a cusp such as a positive distance between coincident points
        // the central gradient vanishes. Test tiny moves deterministically
        // and restart only if one actually decreases the objective.
        if next.is_none() {
            let mut lowest = error;
            for i in 0..x.len() {
                for delta in [1e-5, -1e-5] {
                    let mut candidate = x.clone();
                    candidate[i] += delta;
                    if let Ok(r) = sample(&candidate) {
                        let trial = cost(&scaled(&r));
                        if trial < lowest {
                            lowest = trial;
                            next = Some((candidate, r));
                        }
                    }
                }
            }
            damping = 1e-4;
        }
        let Some((candidate, r)) = next else { break };
        x = candidate;
        residuals = r;
        iterations += 1;
        if cost(&residuals) < best.0 {
            best = (cost(&residuals), x.clone(), residuals.clone());
        }
    }
    // For a conflict return the least raw error encountered. The weighted
    // objective can change between steps as segments change length.
    if residuals.iter().any(|r| r.abs() > TOLERANCE) {
        (_, x, residuals) = best;
    }
    let mut j = rules.jacobian(&x)?;
    scale_rows(&mut j, &[]);
    Ok(Solution {
        rank: triangularize(&mut j, x.len(), 1e-7),
        x,
        residuals,
        iterations,
    })
}

#[cfg(test)]
mod tests;
