use super::*;

// Symmetric Jacobi rotations diagonalize the covariance and accumulate the
// principal axes as columns. The least-variance axis is the plane normal.
fn least_axis(mut m: [V; 3]) -> Result<V, Fault> {
    let mut axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let trace = m[0][0] + m[1][1] + m[2][2];
    for _ in 0..12 {
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if m[i][j].abs() <= 1e-15 * trace {
                continue;
            }
            let (s, c) = (0.5 * (2. * m[i][j]).atan2(m[j][j] - m[i][i])).sin_cos();
            let rotate = |a: f64, b: f64| (c * a - s * b, s * a + c * b);
            for row in m.iter_mut().chain(axes.iter_mut()) {
                (row[i], row[j]) = rotate(row[i], row[j]);
            }
            for k in 0..3 {
                (m[i][k], m[j][k]) = rotate(m[i][k], m[j][k]);
            }
        }
    }
    let mut indices = [0, 1, 2];
    indices.sort_by(|&i, &j| m[i][i].total_cmp(&m[j][j]));
    let [i, j, _] = indices;
    if m[j][j] - m[i][i] <= 1e-14 * trace {
        return Err("points do not define a unique stable plane".into());
    }
    let n = axes.map(|row| row[i]);
    let dominant = n
        .into_iter()
        .max_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap();
    Ok(scale(n, dominant.signum()))
}

pub(super) fn fit_plane(mut points: Vec<V>) -> Answer {
    let reference = points[0];
    for p in &mut points {
        *p = sub(*p, reference);
    }
    let count = points.len() as f64;
    let origin = scale(points.iter().copied().fold([0.; 3], add), 1. / count);
    let mut matrix = [[0.; 3]; 3];
    for &p in &points {
        let q = sub(p, origin);
        for (row, weight) in matrix.iter_mut().zip(q) {
            *row = add(*row, scale(q, weight));
        }
    }
    if matrix[0][0] + matrix[1][1] + matrix[2][2] <= count * EPS * EPS {
        return Err("plane fit points are too close together".into());
    }
    let n = least_axis(matrix)?;
    let mut sum = 0.;
    let mut max = 0.0_f64;
    for p in points {
        let error = dot(sub(p, origin), n).abs();
        max = max.max(error);
        sum += error * error;
    }
    Ok(
        json!({"origin":add(reference,origin),"normal":n,"rmsError":(sum/count).sqrt(),"maxError":max}),
    )
}
