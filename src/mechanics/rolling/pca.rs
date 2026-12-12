//! Covariance frame from largest to smallest principal spread.
use crate::model::math::{add, scale, sub, V};

const XYZ: [V; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

pub(crate) fn axes(points: &[[f32; 3]]) -> [V; 3] {
    if points.is_empty() {
        return XYZ;
    }
    let mean = scale(
        points.iter().fold([0.; 3], |s, p| add(s, p.map(f64::from))),
        1. / points.len() as f64,
    );
    let mut m = [[0.; 3]; 3];
    for p in points {
        let d = sub(p.map(f64::from), mean);
        for (i, row) in m.iter_mut().enumerate() {
            *row = add(*row, scale(d, d[i]));
        }
    }
    frame(m)
}

fn rotate(a: &mut [V; 3], i: usize, j: usize, c: f64, s: f64) {
    let (u, v) = (a[i], a[j]);
    a[i] = sub(scale(u, c), scale(v, s));
    a[j] = add(scale(u, s), scale(v, c));
}

pub(super) fn frame(mut m: [V; 3]) -> [V; 3] {
    let mut vectors = XYZ;
    let eps = (m[0][0] + m[1][1] + m[2][2]).abs() * 1e-14;
    for _ in 0..10 {
        let mut changed = false;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if m[i][j].abs() <= eps {
                continue;
            }
            changed = true;
            // Symmetric Jacobi sweep. Store each eigenvector as a row.
            let (s, c) = (0.5 * (2. * m[i][j]).atan2(m[j][j] - m[i][i])).sin_cos();
            rotate(&mut vectors, i, j, c, s);
            rotate(&mut m, i, j, c, s);
            for row in &mut m {
                (row[i], row[j]) = (c * row[i] - s * row[j], s * row[i] + c * row[j]);
            }
        }
        if !changed {
            break;
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| m[b][b].total_cmp(&m[a][a]));
    order.map(|i| {
        let v = vectors[i];
        let k = (0..3)
            .max_by(|&a, &b| v[a].abs().total_cmp(&v[b].abs()))
            .unwrap();
        if v[k] < 0. {
            scale(v, -1.)
        } else {
            v
        }
    })
}
