//! Local least-squares solve for sketch coordinates in millimetres.
//! Residuals are distances in mm or wrapped angles in radians.
use super::rules::Rules;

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

// Orthogonal row rotations triangularize the augmented system directly,
// avoiding the loss of precision from forming the normal equations JᵀJ.
fn triangularize(rows: &mut [Vec<f64>], variables: usize, threshold: f64) -> usize {
    let mut rank = 0;
    for column in 0..variables {
        let Some((pivot, rest)) = rows[rank..].split_first_mut() else {
            break;
        };
        for row in rest {
            let (a, b) = (pivot[column], row[column]);
            if b == 0. {
                continue;
            }
            let length = a.hypot(b);
            let (c, s) = (a / length, b / length);
            pivot[column] = length;
            row[column] = 0.;
            for (u, v) in pivot[column + 1..].iter_mut().zip(&mut row[column + 1..]) {
                (*u, *v) = (c * *u + s * *v, c * *v - s * *u);
            }
        }
        if pivot[column].abs() > threshold {
            rank += 1;
        }
    }
    rank
}

// The fix constraints have a single nonzero derivative. A short, fixed
// reference line must not drown out the angle of a longer, movable line.
fn anchors(jacobian: &[Vec<f64>], variables: usize) -> Vec<bool> {
    let mut fixed = vec![false; variables];
    for row in jacobian {
        let mut nonzero = row.iter().enumerate().filter(|(_, v)| v.abs() > 1e-12);
        if let (Some((i, _)), None) = (nonzero.next(), nonzero.next()) {
            fixed[i] = true;
        }
    }
    fixed
}

// Scale each equation and its residual by the same local sensitivity.
// An angle error on a long line then carries its effect in millimetres.
fn scale_rows(jacobian: &mut [Vec<f64>], fixed: &[bool]) -> Vec<f64> {
    jacobian
        .iter_mut()
        .map(|row| {
            let free = row
                .iter()
                .zip(fixed)
                .filter_map(|(v, locked)| (!locked).then_some(v.abs()))
                .fold(0., f64::max);
            let scale = if free > 1e-12 {
                free
            } else {
                row.iter().map(|v| v.abs()).fold(0., f64::max)
            };
            if scale <= 1e-12 {
                return 1.;
            }
            for v in row {
                *v /= scale;
            }
            scale
        })
        .collect()
}

// Minimize ||J dx + r||² + damping ||dx||². The extra diagonal rows
// give free directions a zero step even in a rank-deficient sketch.
fn step(jacobian: &[Vec<f64>], residuals: &[f64], x: &[f64], damping: f64) -> Vec<f64> {
    let n = x.len();
    let mut rows = vec![vec![0.; n + 1]; n + residuals.len()];
    for (i, row) in rows[..n].iter_mut().enumerate() {
        row[i] = damping.sqrt();
    }
    for ((row, j), r) in rows[n..].iter_mut().zip(jacobian).zip(residuals) {
        row[..n].copy_from_slice(j);
        row[n] = -r;
    }
    triangularize(&mut rows, n, 0.);
    let mut dx = vec![0.; n];
    for (i, row) in rows[..n].iter().enumerate().rev() {
        let known = row[i + 1..n]
            .iter()
            .zip(&dx[i + 1..])
            .map(|(a, b)| a * b)
            .sum::<f64>();
        dx[i] = (row[n] - known) / row[i];
    }
    x.iter().zip(dx).map(|(v, d)| v + d).collect()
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
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn run(x: Vec<f64>, constraints: Value) -> Solution {
        let indices = ["A", "B", "C"]
            .into_iter()
            .take(x.len() / 2)
            .enumerate()
            .map(|(i, name)| (name.to_string(), i))
            .collect();
        let rules = Rules::parse(constraints, &indices).unwrap();
        solve(x, &rules).unwrap()
    }

    #[test]
    fn free_translation_is_preserved_and_redundancy_detected() {
        let s = run(
            vec![2., 4., 7., 9.],
            json!([
                {"type":"delta_u","points":["A","B"],"value_mm":15},
                {"type":"delta_u","points":["B","A"],"value_mm":-15},
                {"type":"horizontal","points":["A","B"]}
            ]),
        );
        assert_eq!(s.rank, 2);
        for (v, goal) in s.x.iter().zip([-3., 6.5, 12., 6.5]) {
            assert!((v - goal).abs() < TOLERANCE);
        }
        let free = run(vec![3., -4.], json!([]));
        assert_eq!((free.rank, free.iterations), (0, 0));
        assert_eq!(free.x, [3., -4.]);
    }

    #[test]
    fn angles_solve_at_different_scales_and_across_the_wrap() {
        for radius in [20., 1000.] {
            for degrees in [-170., -90., 0., 30., 90., 170.] {
                let s = run(
                    vec![0., 0., 20., 0., -radius, 0.],
                    json!([
                        {"type":"fix","points":["A"],"at_mm":[0,0]},
                        {"type":"fix","points":["B"],"at_mm":[20,0]},
                        {"type":"distance","points":["A","C"],"value_mm":radius},
                        {"type":"angle","points":["A","B","A","C"],"value_deg":degrees}
                    ]),
                );
                assert_eq!(s.rank, 6);
                assert!(
                    s.residuals.iter().all(|r| r.abs() <= TOLERANCE),
                    "{:?}",
                    s.residuals
                );
            }
        }
    }

    #[test]
    fn coincident_seeds_can_separate_and_conflicts_keep_residuals() {
        let s = run(
            vec![0.; 4],
            json!([
                {"type":"fix","points":["A"],"at_mm":[0,0]},
                {"type":"distance","points":["A","B"],"value_mm":8},
                {"type":"vertical","points":["A","B"]}
            ]),
        );
        assert_eq!(s.rank, 4);
        assert!(s.residuals.iter().all(|r| r.abs() <= TOLERANCE));
        let conflict = run(
            vec![5., 0.],
            json!([
                {"type":"fix","points":["A"],"at_mm":[1,0]},
                {"type":"fix","points":["A"],"at_mm":[3,0]}
            ]),
        );
        assert_eq!(conflict.rank, 2);
        assert!((conflict.x[0] - 2.).abs() < TOLERANCE);
        assert!(conflict.residuals[0].abs() > 0.99);
    }

    #[test]
    fn moving_a_tiny_triangle_away_from_the_origin_preserves_rotation() {
        for x in [0., 1000., 10000.] {
            let s = run(
                vec![x, 0., x + 0.01, 0., x + 0.01, 0.01],
                json!([
                    {"type":"fix","points":["A"],"at_mm":[x,0]},
                    {"type":"distance","points":["A","B"],"value_mm":0.01},
                    {"type":"distance","points":["B","C"],"value_mm":0.01},
                    {"type":"distance","points":["A","C"],"value_mm":0.01414213562373095},
                    {"type":"perpendicular","points":["A","B","B","C"]}
                ]),
            );
            assert_eq!(s.rank, 5);
        }
    }
}
