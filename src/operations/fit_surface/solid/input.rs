use super::{Fault, SplineSurface, Unit, Value, V};
use crate::{
    model::math::{cross, dot, scale, sub, unit},
    operations::{
        surface_error::MAX_POINTS,
        vision::section::{self, Trace},
    },
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Request {
    pub name: String,
    #[serde(default)]
    pub unit: Unit,
    pub sections: Vec<Value>,
    pub tolerance: f64,
    pub min_wall_mm: f64,
    pub max_rows: Option<usize>,
    pub max_columns: Option<usize>,
    pub v: Option<Vec<f64>>,
    pub checkpoints: Option<Vec<V>>,
}

pub(super) struct Scans {
    pub top: SplineSurface,
    pub bottom: SplineSurface,
    pub down: V,
    pub reverse: bool,
    pub points: Vec<V>,
    pub observations: usize,
}

impl Request {
    pub fn read(&mut self) -> Result<Scans, Fault> {
        if !(2..=64).contains(&self.sections.len()) {
            return Err("supply 2..64 filled sections".into());
        }
        let factor = self.unit.metres();
        let mut top = SplineSurface {
            grid: vec![],
            tolerance: self.tolerance * factor,
            u: None,
            v: self.v.take(),
            flip: false,
        };
        let mut bottom = top.clone();
        let mut points = vec![];
        let mut pixels = 0;
        let mut frame = None;
        let mut previous = 0.;
        let mut direction = 0.;
        for (i, input) in self.sections.drain(..).enumerate() {
            let remaining = (MAX_POINTS - points.len()) / 2;
            let drawing = section::read(input, remaining, &mut pixels)
                .map_err(|e| format!("sections[{i}]: {}", e.message))?;
            // read has already rejected zero and collinear pixel steps.
            let right = unit(drawing.right).unwrap();
            let down = unit(drawing.down).unwrap();
            let (r, d, origin) = *frame.get_or_insert((right, down, drawing.origin));
            if dot(r, right) < 1. - 1e-12 || dot(d, down) < 1. - 1e-12 {
                return Err(
                    format!("sections[{i}]: keep right and down aligned across cuts").into(),
                );
            }
            let station = dot(cross(r, d), sub(drawing.origin, origin));
            if i == 1 {
                direction = (station - previous).signum();
            }
            if !station.is_finite() || (i > 0 && (station - previous) * direction <= 0.) {
                return Err(
                    format!("sections[{i}]: supply distinct parallel planes in order").into(),
                );
            }
            previous = station;
            for (surface, trace) in [(&mut top, Trace::Upper), (&mut bottom, Trace::Lower)] {
                let row: Vec<_> = drawing
                    .points(trace)
                    .into_iter()
                    .map(|p| scale(p, factor))
                    .collect();
                points.extend_from_slice(&row);
                surface.grid.push(row);
            }
        }
        let observations = points.len();
        if let Some(extra) = self.checkpoints.take() {
            if extra.is_empty() || observations + extra.len() > MAX_POINTS {
                return Err("supply at least one checkpoint and at most 16384 points total".into());
            }
            points.extend(extra.into_iter().map(|p| scale(p, factor)));
        }
        let (_, down, _) = frame.unwrap();
        Ok(Scans {
            top,
            bottom,
            down,
            reverse: direction < 0.,
            points,
            observations,
        })
    }
}
