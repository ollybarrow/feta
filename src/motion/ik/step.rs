//! Damped least squares in three task dimensions, with projected line search.
use super::chain::{Bound, Chain};
use crate::motion::transform::{dot, len, scale, sub, V};

fn inverse_action(columns: &[V], residual: V) -> Option<V> {
    // Solve (J J^T + lambda^2 I) y = residual. Positive damping makes
    // the matrix positive definite even at a completely straight elbow.
    let mut a = [[0.; 3]; 3];
    for c in columns {
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += c[i] * c[j];
            }
        }
    }
    let damping = 1e-8 * (a[0][0] + a[1][1] + a[2][2]);
    if !damping.is_finite() || damping == 0. {
        return None;
    }
    let mut y = residual;
    for i in 0..3 {
        a[i][i] += damping;
        let inv = 1. / a[i][i];
        a[i] = scale(a[i], inv);
        y[i] *= inv;
        for j in 0..3 {
            if j != i {
                let factor = a[j][i];
                a[j] = sub(a[j], scale(a[i], factor));
                y[j] -= factor * y[i];
            }
        }
    }
    Some(y)
}

fn direction(q: &[f64], limits: &[Bound], mut jac: Vec<V>, e: V) -> Option<Vec<f64>> {
    // Remove outward velocities on active bounds and let the other
    // controls compensate. This also handles redundant collinear slides.
    loop {
        let y = inverse_action(&jac, e)?;
        let mut changed = false;
        let mut delta = Vec::new();
        for ((&x, b), c) in q.iter().zip(limits).zip(&mut jac) {
            let d = dot(*c, y) * b.step;
            if !d.is_finite() {
                return None;
            }
            if (d < 0. && x <= b.low) || (d > 0. && x >= b.high) {
                *c = [0.; 3];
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
    pub actual: V,
    pub error: f64,
    pub iterations: usize,
}

pub(super) fn fit(
    chain: &Chain,
    time: f64,
    target: V,
    prior: Option<&[f64]>,
    tolerance: f64,
) -> Fit {
    let start = prior.unwrap_or(&chain.seed);
    let limits = chain.limits(prior);
    let mut best = Fit {
        q: start.to_vec(),
        actual: [0.; 3],
        error: f64::INFINITY,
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
            let (actual, jac) = chain.evaluate(time, &q);
            let residual = sub(target, actual);
            let error = len(residual);
            if error < best.error {
                best.q.clone_from(&q);
                best.actual = actual;
                best.error = error;
            }
            if error <= tolerance.min(1e-8) || best.iterations >= 192 {
                return best;
            }
            best.iterations += 1;
            let Some(delta) = direction(&q, &limits, jac, residual) else {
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
                let (point, _) = chain.evaluate(time, &trial);
                (len(sub(target, point)) < error).then_some(trial)
            });
            let Some(next) = improved else {
                break;
            };
            q = next;
        }
        if best.error <= tolerance {
            break;
        }
    }
    best
}
