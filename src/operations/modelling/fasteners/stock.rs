//! Choose under-head stock and the two bearing planes together.
use super::{arg, Result, Value};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    setback_mm: f64,
    min_floor_mm: f64,
    clearance_mm: f64,
}

pub(super) fn schema() -> Value {
    json!({
        "type":"object","additionalProperties":false,
        "description":"Recess both ends. Cut round counterbores and hex nut traps, leaving the head and bolt tip inside the envelope. Bakes both panels. Replay from uncut stock for revisions.",
        "properties":{
            "setbackMm":{"type":"number","minimum":0,"description":"Minimum inset of both the head and the bolt tip from their outside faces."},
            "minFloorMm":{"type":"number","exclusiveMinimum":0,"description":"Minimum residual panel thickness under each seat."},
            "clearanceMm":{"type":"number","minimum":0.01,"description":"Minimum gap per side at the head and nut flats. Must keep hex corners from turning past the flats."}
        },
        "required":["setbackMm","minFloorMm","clearanceMm"]
    })
}

pub(super) struct Recess {
    pub depth: [f64; 2],
    pub floor: [f64; 2],
    pub gap: f64,
    pub setback: f64,
}

pub(super) fn choose(
    args: &Value,
    span: f64,
    panels: [f64; 2],
    head_height: f64,
    nut_stack: f64,
) -> Result<(f64, Option<Recess>)> {
    let mut lengths: Vec<f64> = arg(args, "stockLengthsMm")?;
    if !(1..=64).contains(&lengths.len()) || lengths.iter().any(|x| *x <= 0.) {
        return Err("expected 1 to 64 positive stock lengths".into());
    }
    lengths.sort_by(f64::total_cmp);
    let stock = lengths.into_iter().map(|l| l / 1000.);
    let Some(options) = args.get("recess") else {
        let required = span + nut_stack;
        return stock
            .filter(|l| *l + 1e-12 >= required)
            .map(|l| (l, None))
            .next()
            .ok_or_else(|| {
                format!("stock must reach {:.6} mm under the head", required * 1000.).into()
            });
    };
    let request: Request = serde_json::from_value(options.clone())?;
    if request.setback_mm < 0. || request.min_floor_mm <= 0. || request.clearance_mm < 0.01 {
        return Err("invalid recess setback, floor or side clearance".into());
    }
    let setback = request.setback_mm / 1000.;
    let [a, b] = panels.map(|t| t - request.min_floor_mm / 1000.);
    for length in stock {
        // At the minimum requested projection, head and nut depths sum to
        // D. Deeper nut cuts only remove material and cannot hide the tip.
        let d = span - length + nut_stack;
        let lo = (head_height + setback).max(d - b);
        let hi = a.min(span - length - setback);
        if lo > hi + 1e-12 {
            continue;
        }
        // Maximise the thinner floor, subject to both exterior limits.
        let front = ((panels[0] - panels[1] + d) * 0.5).max(lo).min(hi);
        let depth = [front, d - front];
        let floor = [panels[0] - front, panels[1] - depth[1]];
        return Ok((
            length,
            Some(Recess {
                depth,
                floor,
                gap: request.clearance_mm / 1000.,
                setback,
            }),
        ));
    }
    Err("no stock length satisfies both setbacks, nut projection and minimum floors".into())
}
