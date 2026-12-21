//! Damped least squares for point and pose goals, with projected line search.
use super::chain::{Bound, Chain};
use super::{
    pose::{Pose, Residual, Twist},
    Request,
};
use std::array::from_fn;

fn inverse_action(columns: &[Twist], residual: Twist, n: usize) -> Option<Twist> {
    // Solve (J J^T + lambda^2 I) y = residual. Positive damping makes
    // the matrix positive definite even at a completely straight elbow.
    let mut a = [[0.; 6]; 6];
    for c in columns {
        for i in 0..n {
            for j in 0..n {
                a[i][j] += c[i] * c[j];
            }
        }
    }
    let damping = 1e-8 * (0..n).map(|i| a[i][i]).sum::<f64>();
    if !damping.is_finite() || damping == 0. {
        return None;
    }
    let mut y = residual;
    for i in 0..n {
        a[i][i] += damping;
        let inv = 1. / a[i][i];
        a[i] = a[i].map(|v| v * inv);
        y[i] *= inv;
        for j in 0..n {
            if j != i {
                let factor = a[j][i];
                a[j] = from_fn(|k| a[j][k] - a[i][k] * factor);
                y[j] -= factor * y[i];
            }
        }
    }
    Some(y)
}

fn direction(
    q: &[f64],
    limits: &[Bound],
    mut jac: Vec<Twist>,
    e: Twist,
    n: usize,
) -> Option<Vec<f64>> {
    // Remove outward velocities on active bounds and let the other
    // controls compensate. This also handles redundant collinear slides.
    loop {
        let y = inverse_action(&jac, e, n)?;
        let mut changed = false;
        let mut delta = Vec::new();
        for ((&x, b), c) in q.iter().zip(limits).zip(&mut jac) {
            let d = c.iter().zip(y).map(|(a, b)| a * b).sum::<f64>() * b.step;
            if !d.is_finite() {
                return None;
            }
            if (d < 0. && x <= b.low) || (d > 0. && x >= b.high) {
                *c = [0.; 6];
                changed = true;
            }
            delta.push(d);
        }
        if !changed {
            return Some(delta);
        }
    }
}

pub(super) struct Fit {
    pub q: Vec<f64>,
    pub actual: Pose,
    pub error: Residual,
    pub iterations: usize,
}

pub(super) fn fit(
    chain: &Chain,
    time: f64,
    target: Pose,
    prior: Option<&[f64]>,
    r: &Request,
) -> Fit {
    let start = prior.unwrap_or(&chain.seed);
    let limits = chain.limits(prior);
    let weight = r.weight();
    let n = if weight == 0. { 3 } else { 6 };
    let mut best = Fit {
        q: start.to_vec(),
        actual: target,
        error: Residual {
            twist: [0.; 6],
            distance: f64::INFINITY,
            degrees: 0.,
            cost: f64::INFINITY,
        },
        iterations: 0,
    };
    // Warm start from the preceding pose. If the residual lies in the
    // Jacobian's null space, also try bounded bends in each direction.
    for attempt in 0..=2 * start.len() {
        let mut q = best.q.clone();
        if attempt > 0 {
            let i = (attempt - 1) / 2;
            let b = limits[i];
            let offset = if attempt % 2 == 1 { 0.15 } else { -0.15 };
            q[i] = (q[i] + b.step * offset).clamp(b.low, b.high);
            if best.q == q {
                continue;
            }
        }
        for _ in 0..48 {
            let (actual, jac) = chain.evaluate(time, &q, weight);
            let error = target.residual(actual, weight);
            // A lower combined cost can still put one component out of tolerance.
            let passes = error.passes(r);
            if (passes && !best.error.passes(r))
                || (passes == best.error.passes(r) && error.cost < best.error.cost)
            {
                best.q.clone_from(&q);
                best.actual = actual;
                best.error = error;
            }
            if (passes && error.distance <= 1e-8 && error.degrees <= 1e-6) || best.iterations >= 192
            {
                return best;
            }
            best.iterations += 1;
            let Some(delta) = direction(&q, &limits, jac, error.twist, n) else {
                break;
            };
            let mut step = 1.;
            let improved = (0..14).find_map(|_| {
                let trial = q
                    .iter()
                    .zip(&delta)
                    .zip(&limits)
                    .map(|((&x, &d), b)| (x + step * d).clamp(b.low, b.high))
                    .collect::<Vec<_>>();
                step *= 0.5;
                let (candidate, _) = chain.evaluate(time, &trial, weight);
                let next = target.residual(candidate, weight);
                (next.cost < error.cost || (!passes && next.passes(r))).then_some(trial)
            });
            let Some(next) = improved else {
                break;
            };
            q = next;
        }
        if best.error.passes(r) {
            break;
        }
    }
    best
}
