// Orthogonal row rotations triangularize the augmented system directly,
// avoiding the loss of precision from forming the normal equations JᵀJ.
pub(super) fn triangularize(rows: &mut [Vec<f64>], variables: usize, threshold: f64) -> usize {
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
pub(super) fn anchors(jacobian: &[Vec<f64>], variables: usize) -> Vec<bool> {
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
pub(super) fn scale_rows(jacobian: &mut [Vec<f64>], fixed: &[bool]) -> Vec<f64> {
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
pub(super) fn step(jacobian: &[Vec<f64>], residuals: &[f64], x: &[f64], damping: f64) -> Vec<f64> {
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
