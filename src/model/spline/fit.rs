use super::patch::{length, patches, point};
use super::{Axes, SplineSurface};
use crate::model::math::{sub, within_tolerance};

pub(crate) struct Fit {
    pub surface: SplineSurface,
    pub rows: Vec<usize>,
    pub columns: Vec<usize>,
    pub initial: f64,
    pub error: f64,
    pub accepted: bool,
    pub iterations: usize,
    pub worst: [usize; 2],
}

fn locate(axis: &[f64], x: f64) -> (usize, f64) {
    let i = axis.partition_point(|&t| t <= x).clamp(1, axis.len() - 1) - 1;
    (i, (x - axis[i]) / (axis[i + 1] - axis[i]))
}

fn pick(values: &[f64], indices: &[usize]) -> Vec<f64> {
    indices.iter().map(|&i| values[i]).collect()
}

fn insert(indices: &mut Vec<usize>, index: usize, limit: usize) -> bool {
    if indices.len() < limit {
        if let Err(i) = indices.binary_search(&index) {
            indices.insert(i, index);
            return true;
        }
    }
    false
}

impl SplineSurface {
    fn subset(&self, axes: &Axes, rows: &[usize], cols: &[usize]) -> Self {
        Self {
            grid: rows
                .iter()
                .map(|&r| cols.iter().map(|&c| self.grid[r][c]).collect())
                .collect(),
            u: Some(pick(self.u.as_deref().unwrap_or(&axes.u), cols)),
            v: Some(pick(self.v.as_deref().unwrap_or(&axes.v), rows)),
            tolerance: self.tolerance / 2.,
            flip: self.flip,
        }
    }

    // Refit at the largest parameter-matched residual. Held-out checkpoints
    // never enter the fit. Each step adds at least one distinct row or column.
    pub(crate) fn fit(&self, max_rows: usize, max_cols: usize) -> Result<Fit, String> {
        if !(2..=64).contains(&max_rows) || !(2..=64).contains(&max_cols) {
            return Err("maxRows and maxColumns must be between 2 and 64".into());
        }
        let axes = self.axes()?;
        let mut rows = vec![0, axes.v.len() - 1];
        let mut columns = vec![0, axes.u.len() - 1];
        let mut initial = 0.;
        let mut iterations = 0;
        loop {
            let surface = self.subset(&axes, &rows, &columns);
            let knots = surface.axes()?;
            let net = patches(&surface, &knots);
            let mut error = 0.;
            let mut worst = [0, 0];
            let mut accepted = true;
            for (r, &v) in axes.v.iter().enumerate() {
                let (j, t) = locate(&knots.v, v);
                for (c, &u) in axes.u.iter().enumerate() {
                    let (i, s) = locate(&knots.u, u);
                    let predicted = point(&net[j][i], s, t);
                    let diff = length(sub(self.grid[r][c], predicted));
                    accepted &=
                        within_tolerance(self.grid[r][c], predicted, diff, surface.tolerance);
                    if diff > error {
                        error = diff;
                        worst = [r, c];
                    }
                }
            }
            if iterations == 0 {
                initial = error;
            }
            if !accepted {
                let row = insert(&mut rows, worst[0], max_rows);
                let col = insert(&mut columns, worst[1], max_cols);
                if row || col {
                    iterations += 1;
                    continue;
                }
            }
            return Ok(Fit {
                surface,
                rows,
                columns,
                initial,
                error,
                accepted,
                iterations,
                worst,
            });
        }
    }
}
