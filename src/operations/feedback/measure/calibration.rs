use super::{bounds, Fault};
use crate::session::Session;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Calibration {
    nominal_mm: Vec<f64>,
    measured_mm: Vec<f64>,
}

pub(super) struct Fit {
    pub(super) scale: f64,
    pub(super) max_residual: f64,
    pub(super) low: f64,
    pub(super) high: f64,
}

impl Calibration {
    pub(super) fn fit(&self, target: f64) -> Result<Fit, Fault> {
        // Reuse the existing bounded regression and its checks on slope,
        // sample count, distinct nominal values and matched pairs.
        let output = crate::operations::run(
            &mut Session::default(),
            "print_axis_calibration",
            json!({"nominalMm":self.nominal_mm,"measuredMm":self.measured_mm,"targetMm":target}),
        )?;
        let scale = output["scale"]
            .as_f64()
            .ok_or("missing calibration slope")?;
        let offset = output["offsetMm"]
            .as_f64()
            .ok_or("missing calibration intercept")?;
        let max_residual = self
            .nominal_mm
            .iter()
            .zip(&self.measured_mm)
            .map(|(x, y)| (x * scale + offset - y).abs())
            .fold(0., f64::max);
        let (low, high) = bounds(&self.nominal_mm);
        Ok(Fit {
            scale,
            max_residual,
            low,
            high,
        })
    }
}
