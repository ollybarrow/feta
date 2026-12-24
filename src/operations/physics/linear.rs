//! Symmetric positive-definite systems for truss stiffness, heat conductance
//! and the hydraulic Newton tangent. Prescribed values need not be zero.
use super::Result;

pub(in crate::operations) struct Matrix(Vec<Vec<f64>>);

impl Matrix {
    pub(in crate::operations) fn new(n: usize) -> Self {
        Self(vec![vec![0.; n]; n])
    }

    /// Assemble one local operator k ggᵀ using signed direction coefficients.
    pub(in crate::operations) fn add(&mut self, k: f64, g: &[(usize, f64)]) {
        for &(i, a) in g {
            for &(j, b) in g {
                self.0[i][j] += k * a * b;
            }
        }
    }

    pub(in crate::operations) fn solve(
        &self,
        rhs: &[f64],
        fixed: &[Option<f64>],
    ) -> Result<Vec<f64>> {
        let free: Vec<_> = fixed
            .iter()
            .enumerate()
            .filter_map(|(i, x)| x.is_none().then_some(i))
            .collect();
        let mut out: Vec<_> = fixed.iter().map(|v| v.unwrap_or_default()).collect();
        let n = free.len();
        let mut lower = vec![vec![0.; n]; n];
        let mut r = vec![0.; n];
        let scale: Vec<_> = free.iter().map(|&i| self.0[i][i].sqrt()).collect();
        if scale.iter().any(|s| !s.is_finite() || *s <= 0.) {
            return Err("unconnected degree of freedom, check connectivity and supports".into());
        }
        // Scale to unit diagonal so the pivot test is independent of units.
        for (i, &ii) in free.iter().enumerate() {
            let prescribed = dot(&self.0[ii], &out);
            r[i] = (rhs[ii] - prescribed) / scale[i];
            for (j, &jj) in free[..=i].iter().enumerate() {
                let v =
                    self.0[ii][jj] / (scale[i] * scale[j]) - dot(&lower[i][..j], &lower[j][..j]);
                if i == j {
                    if !v.is_finite() || v <= 1e-12 {
                        return Err("singular or ill-conditioned model, check supports and fixed boundaries on each connected component".into());
                    }
                    lower[i][i] = v.sqrt();
                } else {
                    lower[i][j] = v / lower[j][j];
                }
            }
            r[i] = (r[i] - dot(&lower[i][..i], &r[..i])) / lower[i][i];
        }
        for i in (0..n).rev() {
            let sum: f64 = (i + 1..n).map(|j| lower[j][i] * r[j]).sum();
            r[i] = (r[i] - sum) / lower[i][i];
            out[free[i]] = r[i] / scale[i];
        }
        if out.iter().any(|x| !x.is_finite()) {
            return Err("non-finite solution".into());
        }
        Ok(out)
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(super) fn connection(n: usize, a: usize, b: usize) -> Result<()> {
    if a >= n || b >= n || a == b {
        return Err(format!(
            "expected two distinct zero-based node indices below {n}, got {a} and {b}"
        )
        .into());
    }
    Ok(())
}

pub(super) fn free_residual(balance: &[f64], fixed: &[Option<f64>]) -> f64 {
    balance
        .iter()
        .zip(fixed)
        .filter(|(_, x)| x.is_none())
        .map(|(v, _)| v.abs())
        .fold(0., f64::max)
}
