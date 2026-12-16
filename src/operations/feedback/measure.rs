//! Dimensional acceptance uses every reading. A correction changes the CAD
//! input, never the target or tolerance against which the part was tested.
use super::{Fault, Session};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MAX_ROWS: usize = 64;
pub(super) const MAX_READINGS: usize = 128;
pub(super) const MAX_MM: f64 = 1e6;
pub(super) const MIN_MM: f64 = 1e-6;
pub(super) const MAX_STEP: f64 = 10.;
pub(super) const DEFAULT_STEP: f64 = 0.5;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Calibration {
    nominal_mm: Vec<f64>,
    measured_mm: Vec<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Measurement {
    pub parameter: String,
    target_mm: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    nominal_mm: Option<f64>,
    tolerance_mm: f64,
    #[serde(default)]
    uncertainty_mm: f64,
    measured_mm: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    calibration: Option<Calibration>,
}

impl Measurement {
    pub(super) fn nominal(&self) -> f64 {
        self.nominal_mm.unwrap_or(self.target_mm)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Report {
    pub pass: bool,
    checks: Vec<Value>,
    pub blocked: Vec<Value>,
    pub overrides: BTreeMap<String, f64>,
    pub max_correction_mm: f64,
}

pub(super) fn limit(step: Option<f64>) -> Result<f64, Fault> {
    let step = step.unwrap_or(DEFAULT_STEP);
    if !(0.0..=MAX_STEP).contains(&step) {
        return Err(format!("maxCorrectionMm must be between 0 and {MAX_STEP}").into());
    }
    Ok(step)
}

struct Fit {
    scale: f64,
    max_residual: f64,
    low: f64,
    high: f64,
}

impl Calibration {
    fn fit(&self, target: f64) -> Result<Fit, Fault> {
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

fn bounds(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .fold((MAX_MM, 0.), |(lo, hi), &x| (lo.min(x), hi.max(x)))
}

pub(super) fn evaluate(rows: &[Measurement], step: f64) -> Result<Report, Fault> {
    let mut seen = BTreeSet::new();
    let mut report = Report {
        pass: true,
        checks: Vec::new(),
        blocked: Vec::new(),
        overrides: BTreeMap::new(),
        max_correction_mm: step,
    };
    for row in rows {
        let key = &row.parameter;
        let mut chars = key.chars();
        if key.len() > 128
            || !chars
                .next()
                .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
            || !chars.all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
            || !seen.insert(key)
        {
            return Err("each measurement needs a unique CAD parameter name".into());
        }
        let nominal = row.nominal();
        let target = row.target_mm;
        let tolerance = row.tolerance_mm;
        let uncertainty = row.uncertainty_mm;
        let readings = &row.measured_mm;
        let valid_size = MIN_MM..=MAX_MM;
        if !valid_size.contains(&target)
            || !valid_size.contains(&nominal)
            || !(0.0..=MAX_MM).contains(&tolerance)
            || !(0.0..=MAX_MM).contains(&uncertainty)
            || !(1..=MAX_READINGS).contains(&readings.len())
            || readings.iter().any(|v| !valid_size.contains(v))
        {
            return Err(format!("invalid dimensions, tolerances or readings for {key}").into());
        }
        let fit = match &row.calibration {
            Some(cal) => cal.fit(target)?,
            None => Fit {
                scale: 1.,
                max_residual: 0.,
                low: MIN_MM,
                high: MAX_MM,
            },
        };
        let (low, high) = bounds(readings);
        let mean = readings.iter().sum::<f64>() / readings.len() as f64;
        let worst = (low - target).abs().max((high - target).abs());
        // Tolerate only arithmetic noise at the magnitude of the readings.
        let eps = 8. * f64::EPSILON * target.max(high).max(1.);
        let pass = worst + uncertainty <= tolerance + eps;
        let uncertain = !pass && worst <= tolerance + uncertainty + eps;
        let status = if pass {
            "pass"
        } else if uncertain {
            "inconclusive"
        } else {
            "fail"
        };
        let mut check = json!({
            "parameter":key,"nominalMm":nominal,"targetMm":target,"toleranceMm":tolerance,
            "samples":readings.len(),"meanMm":mean,"biasMm":mean-nominal,
            "readingRangeMm":[low,high],"uncertaintyMm":uncertainty,
            "worstErrorMm":worst,"marginMm":tolerance-worst-uncertainty,
            "pass":pass,"status":status,"singleReading":readings.len()==1,
            "scale":fit.scale,"maxCalibrationResidualMm":fit.max_residual
        });
        if !pass {
            report.pass = false;
            // Centre the entire observed interval, minimising the worst error.
            // Anchor the local model to the physical part so its systematic
            // bias is corrected once, even when a fitted slope is supplied.
            let delta = (target - (low + high) * 0.5) / fit.scale;
            let proposed = nominal + delta;
            // Reserve the observed fit residual at both ends of this change.
            let predicted = (high - low) * 0.5 + uncertainty + 2. * fit.max_residual;
            let reason = if uncertain {
                Some("uncertain_reading")
            } else if predicted > tolerance + eps {
                Some("scatter_exceeds_tolerance")
            } else if !valid_size.contains(&proposed) {
                Some("invalid_dimension")
            } else if nominal < fit.low
                || nominal > fit.high
                || proposed < fit.low
                || proposed > fit.high
            {
                Some("outside_calibration")
            } else if step == 0. || delta.abs() > step + eps || proposed == nominal {
                Some("correction_limit")
            } else {
                None
            };
            check["predictedWorstErrorMm"] = json!(predicted);
            if let Some(reason) = reason {
                report
                    .blocked
                    .push(json!({"parameter":key,"reason":reason}));
            } else {
                check["proposedMm"] = json!(proposed);
                report.overrides.insert(key.clone(), proposed);
            }
        }
        report.checks.push(check);
    }
    // A caller must never receive a partial set of apparently safe changes.
    if !report.blocked.is_empty() {
        report.overrides.clear();
    }
    Ok(report)
}
