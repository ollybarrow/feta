//! Measure an upright full-size rectangular stencil in its own plane.
mod features;
mod frame;

use super::{
    contours::{self, Point},
    mask::Source,
    Result,
};
pub(in crate::operations) use features::Opening;
use serde_json::{json, Value};

// Expand straight runs to the midpoints between *pixel centres* on either
// side of the threshold. Do not use simplified polygon corners as samples.
fn crossings(ring: &[Point]) -> Vec<Point> {
    let mut out = Vec::new();
    for (&[x, y], &[u, v]) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let n = ((u - x).abs() + (v - y).abs()) as usize;
        for i in 0..n {
            let t = (i as f64 + 0.5) / n as f64;
            out.push([x + t * (u - x), y + t * (v - y)]);
        }
    }
    out
}

pub(in crate::operations) fn read(
    args: &Value,
    size: Point,
    tolerance: f64,
) -> Result<(Value, Vec<Opening>)> {
    let mut source = json!({});
    for key in ["imageBase64", "threshold", "mode", "crop"] {
        if let Some(v) = args.get(key) {
            source[key] = v.clone();
        }
    }
    let mask = serde_json::from_value::<Source>(source)?.decode()?;
    if mask.border {
        return Err("include background on all sides of the complete template".into());
    }
    let (mut outer, cutouts): (Vec<_>, Vec<_>) = contours::loops(&mask)?
        .into_iter()
        .partition(|r| contours::area(r) > 0.);
    if outer.len() != 1 || !(1..=32).contains(&cutouts.len()) {
        return Err("isolate one solid rectangular template with 1–32 clear cutouts".into());
    }
    let frame = frame::Frame::fit(&crossings(&outer.remove(0)), size)?;
    let pitch = frame.pitch()?;
    // Allow roundoff from subtracting adjacent rectified coordinates.
    if pitch / 2. > tolerance + 16. * f64::EPSILON * size[0].max(size[1]) {
        return Err(format!(
            "increase image resolution: half the corner pixel pitch is {:.4} mm",
            pitch / 2.
        )
        .into());
    }
    let mut openings = Vec::new();
    let mut count = 0;
    for ring in cutouts {
        let samples = crossings(&ring)
            .into_iter()
            .map(|p| frame.project(p))
            .collect::<Result<Vec<_>>>()?;
        count += samples.len();
        if count > 16384 {
            return Err("template exceeds 16384 aperture crossings".into());
        }
        openings.push(features::fit(samples, pitch, tolerance)?);
    }
    Ok((
        json!({"cornersPx":frame.corners,"sizeMm":size,"cornerPitchMm":pitch,
        "samples":count,"mode":mask.mode,"threshold":mask.threshold}),
        openings,
    ))
}
