//! Read each quantity from the rebuilt mesh. No candidate can redefine a check.
mod metrics;

use super::{Criterion, Fault, Metric, Request, Session, Value};
use crate::{
    manufacture,
    model::Mesh,
    operations::{spatial, structural},
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Evaluation {
    pub report: Value,
    pub scores: Vec<f64>,
}

struct Measurements<'a> {
    meshes: Vec<&'a Mesh>,
    geometry: BTreeMap<&'a str, Value>,
    gaps: BTreeMap<(usize, usize), f64>,
    interference: Value,
    beam: Value,
}

fn check(c: &Criterion, actual: Result<f64, Fault>) -> Value {
    let mut result = json!(c);
    let actual = match actual {
        Ok(n) => n,
        Err(fault) => {
            result["pass"] = json!(false);
            result["actual"] = Value::Null;
            result["reason"] = json!(fault.message);
            return result;
        }
    };
    // Span and volume are computed on f32 geometry. Permit relative
    // round-off, never a fixed allowance that could erase a small gap.
    let outside = |bound: f64| {
        matches!(
            c.metric,
            Metric::Triangles | Metric::Parts | Metric::InterferencePairs
        ) || (actual - bound).abs() > 4. * f64::from(f32::EPSILON) * bound
    };
    result["actual"] = json!(actual);
    let reason = if c.min.is_some_and(|v| actual < v && outside(v)) {
        Some("below_min")
    } else if c.max.is_some_and(|v| actual > v && outside(v)) {
        Some("above_max")
    } else {
        None
    };
    result["pass"] = json!(reason.is_none());
    if let Some(reason) = reason {
        result["reason"] = json!(reason);
    }
    result
}

fn advice(code: &str) -> &'static str {
    match code {
        "thin_wall" => "Increase thickness at the reported segment, then rerun the wall screen.",
        "wall_unverified" => {
            "Inspect geometry and split complex parts before rechecking thickness."
        }
        "overhang" => "Reorient the part, add supports or reduce the unsupported slope.",
        "orientation" => "Repair inconsistent winding and check outward normals.",
        "duplicate_faces" => "Remove duplicate triangles and check welded seams.",
        _ => "Close boundaries and repair non-manifold or zero-volume shells before fabrication.",
    }
}

pub(super) fn evaluate(s: &Session, req: &Request, review: bool) -> Result<Evaluation, Fault> {
    let meshes = s.meshes();
    if meshes.is_empty() {
        return Err("load or put geometry before checking requirements".into());
    }
    if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 2_000_000 {
        return Err("variant checks support up to 2000000 triangles per scene".into());
    }
    let scan = review
        || req
            .requirements
            .iter()
            .chain(&req.objectives)
            .any(|c| c.metric == Metric::InterferencePairs);
    let interference = if scan && meshes.len() > 1 {
        spatial::interference(&meshes, 0., 16)?
    } else {
        json!({"count":0,"hits":[],"surfaceOnly":[],"units":"m","truncated":false})
    };
    let beam = match &req.load_case {
        Some(case) => {
            let result = structural::run(s, "simulate_load", case.clone())?;
            if let Some(density) = req.density_gcm3 {
                let actual = result["material"]["densityKgM3"]
                    .as_f64()
                    .ok_or("missing material density")?
                    / 1000.;
                if (actual - density).abs() > 1e-9 * actual {
                    return Err("densityGcm3 must agree with the material in loadCase".into());
                }
            }
            result
        }
        None => Value::Null,
    };
    let mut data = Measurements {
        beam,
        meshes,
        geometry: BTreeMap::new(),
        gaps: BTreeMap::new(),
        interference,
    };
    let checks: Vec<Value> = req
        .requirements
        .iter()
        .map(|c| check(c, data.read(c, req)))
        .collect();
    let mut pass = checks.iter().all(|c| c["pass"] == true);
    let mut recommendations = BTreeSet::new();
    if !pass {
        recommendations.insert("Adjust failing dimensions or repair unavailable measurements. Keep the requested limits fixed.");
    }
    let mut report = json!({"checks":checks});
    if review && data.interference["count"] != 0 {
        pass = false;
        recommendations.insert("Inspect contacting or overlapping pairs. Separate unintended contacts and confirm intended mates.");
    }
    if let Some(m) = &req.manufacture {
        let screen = manufacture::screen(s, m.wall_mm, m.overhang_deg)?;
        pass &= screen["pass"] == true;
        let mut issues = Vec::new();
        for part in screen["parts"]
            .as_array()
            .ok_or("missing manufacture report")?
        {
            if part["pass"] != true {
                for issue in part["issues"].as_array().into_iter().flatten() {
                    recommendations.insert(advice(issue.as_str().unwrap_or_default()));
                }
                issues.push(json!({"part":part["name"],"issues":part["issues"],
                    "minWallMm":part["min_wall_mm"],"thinnestSegmentMm":part["thinnest_segment_mm"],
                    "overhangAreaMm2":part["overhang_area_mm2"]}));
            }
        }
        report["manufacture"] = json!({"pass":screen["pass"],"partsChecked":data.meshes.len(),
            "wallMm":m.wall_mm,"overhangDeg":m.overhang_deg,"issues":issues});
    }
    if req.load_case.is_some() {
        pass &= data.beam["pass"] == true;
        recommendations.extend(
            data.beam["advice"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
        report["loadCase"] = data.beam.clone();
    }
    if review {
        report["recommendations"] = json!(recommendations);
    }
    report["pass"] = json!(pass);
    let scores = req
        .objectives
        .iter()
        .map(|c| data.read(c, req))
        .collect::<Result<_, _>>()?;
    if scan {
        report["interference"] = data.interference;
    }
    Ok(Evaluation { report, scores })
}
