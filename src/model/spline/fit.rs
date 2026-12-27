use super::patch::{length, patches, point};
use super::{knots, locate, Axes, SplineSurface};
use crate::model::math::{add, scale, sub, valid_coord, valid_length, within_tolerance, V};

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

// Each observation addresses one horizontal station. Regular grids
// already share columns. For traces with different resolutions, only
// allocate the observed indices into the union of their stations.
struct Survey {
    axes: Axes,
    indices: Vec<Vec<usize>>,
}

impl Survey {
    fn sample(&self, grid: &[Vec<V>], r: usize, c: usize) -> V {
        let row = &grid[r];
        let ids = &self.indices[r];
        match ids.binary_search(&c) {
            Ok(i) => row[i],
            Err(i) => {
                // Both endpoints are always present. Only interpolate
                // when a different drawing supplied the new knot.
                let u = &self.axes.u;
                let first = u[ids[i - 1]];
                let t = (u[c] - first) / (u[ids[i]] - first);
                add(row[i - 1], scale(sub(row[i], row[i - 1]), t))
            }
        }
    }
}

impl SplineSurface {
    fn subset(&self, survey: &Survey, rows: &[usize], cols: &[usize]) -> Self {
        let axes = &survey.axes;
        Self {
            grid: rows
                .iter()
                .map(|&r| {
                    cols.iter()
                        .map(|&c| survey.sample(&self.grid, r, c))
                        .collect()
                })
                .collect(),
            u: Some(pick(self.u.as_deref().unwrap_or(&axes.u), cols)),
            v: Some(pick(self.v.as_deref().unwrap_or(&axes.v), rows)),
            tolerance: self.tolerance / 2.,
            flip: self.flip,
        }
    }

    pub(crate) fn fit(&self, max_rows: usize, max_cols: usize) -> Result<Fit, String> {
        let axes = self.axes()?;
        let indices = vec![(0..axes.u.len()).collect(); axes.v.len()];
        self.refine(Survey { axes, indices }, max_rows, max_cols, false)
    }

    // A drawing contributes one sample for every occupied pixel column.
    // Only the final control net must be rectangular and at most 64 × 64.
    pub(crate) fn fit_sections(&self, max_rows: usize, max_cols: usize) -> Result<Fit, String> {
        self.fit_traces(max_rows, max_cols, false)
    }

    pub(crate) fn fit_traces(
        &self,
        max_rows: usize,
        max_cols: usize,
        keep_rows: bool,
    ) -> Result<Fit, String> {
        if !(2..=64).contains(&self.grid.len())
            || self.u.is_some()
            || self.grid.iter().any(|row| row.len() < 2)
            || !self
                .grid
                .iter()
                .flatten()
                .flatten()
                .copied()
                .all(valid_coord)
            || !valid_length(self.tolerance)
        {
            return Err("invalid section samples or tolerance".into());
        }
        let v = knots(self.v.as_deref(), self.grid.len())?;
        let mut u = Vec::new();
        let mut stations = vec![];
        for row in &self.grid {
            let fractions = knots(None, row.len())?;
            u.extend_from_slice(&fractions);
            stations.push(fractions);
        }
        u.sort_unstable_by(f64::total_cmp);
        u.dedup();
        let indices = stations
            .iter()
            .map(|row| row.iter().map(|&x| u.partition_point(|&a| a < x)).collect())
            .collect();
        let axes = Axes { u, v };
        self.refine(Survey { axes, indices }, max_rows, max_cols, keep_rows)
    }

    // Refit at the largest parameter-matched residual. Held-out checkpoints
    // never enter the fit. Each step adds at least one distinct row or column.
    fn refine(
        &self,
        survey: Survey,
        max_rows: usize,
        max_cols: usize,
        keep_rows: bool,
    ) -> Result<Fit, String> {
        if !(2..=64).contains(&max_rows) || !(2..=64).contains(&max_cols) {
            return Err("maxRows and maxColumns must be between 2 and 64".into());
        }
        let axes = &survey.axes;
        let mut rows = if keep_rows {
            if axes.v.len() > max_rows {
                return Err("solid needs one row per section".into());
            }
            (0..axes.v.len()).collect()
        } else {
            vec![0, axes.v.len() - 1]
        };
        let mut columns = vec![0, axes.u.len() - 1];
        let mut initial = 0.;
        let mut iterations = 0;
        loop {
            let surface = self.subset(&survey, &rows, &columns);
            let knots = surface.axes()?;
            let net = patches(&surface, &knots);
            let mut error = 0.;
            let mut worst = [0, 0];
            let mut accepted = true;
            for (r, &v) in axes.v.iter().enumerate() {
                let (j, t) = locate(&knots.v, v);
                for (c, &id) in survey.indices[r].iter().enumerate() {
                    let u = axes.u[id];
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
                let col = insert(&mut columns, survey.indices[worst[0]][worst[1]], max_cols);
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
