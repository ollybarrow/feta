//! Read each quantity from the rebuilt mesh. No candidate can redefine a check.
use super::{Criterion, Fault, Metric, Request, Session, Value};
use crate::{
    collision::bvh::Bounds,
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

impl Measurements<'_> {
    fn index(&self, name: &str) -> Result<usize, Fault> {
        self.meshes
            .iter()
            .position(|m| m.name == name)
            .ok_or_else(|| format!("unknown part {name:?}").into())
    }

    fn gap(&mut self, first: usize, second: usize) -> Result<f64, Fault> {
        let pair = (first.min(second), first.max(second));
        if let Some(gap) = self.gaps.get(&pair) {
            return Ok(*gap);
        }
        let parts = [self.meshes[first], self.meshes[second]];
        // Include full containment. Positive surface distance alone can
        // describe one solid embedded entirely inside another.
        let result = spatial::interference(&parts, f64::INFINITY, 1)?;
        closed(&result)?;
        let hit = &result["hits"][0];
        let gap = if hit["kind"] == "containment" {
            0.
        } else {
            hit["distance"]
                .as_f64()
                .ok_or("clearance query returned no nearest pair")?
                * 1000.
        };
        self.gaps.insert(pair, gap);
        Ok(gap)
    }

    fn read(&mut self, c: &Criterion, request: &Request) -> Result<f64, Fault> {
        use Metric::*;
        if c.metric == InterferencePairs {
            closed(&self.interference)?;
            return self.interference["count"]
                .as_f64()
                .ok_or_else(|| "missing contact count".into());
        }
        let selected = match &c.part {
            Some(name) => {
                let index = self.index(name)?;
                if let Some(other) = &c.other {
                    return self.gap(index, self.index(other)?);
                }
                &self.meshes[index..=index]
            }
            None => self.meshes.as_slice(),
        };
        let n = match c.metric {
            Parts => selected.len() as f64,
            Triangles => selected.iter().map(|m| m.indices.len() / 3).sum::<usize>() as f64,
            SpanXMm | SpanYMm | SpanZMm => {
                let axis = match c.metric {
                    SpanXMm => 0,
                    SpanYMm => 1,
                    _ => 2,
                };
                let b = Bounds::of(selected.iter().flat_map(|m| {
                    m.indices
                        .iter()
                        .map(|&i| m.positions[i as usize].map(f64::from))
                }));
                (b.high[axis] - b.low[axis]) * 1000.
            }
            AreaMm2 | VolumeMm3 | MassG | Cost => {
                let mut sum = 0.;
                for m in selected {
                    let shape = self
                        .geometry
                        .entry(&m.name)
                        .or_insert_with(|| spatial::inspect(m));
                    sum += if c.metric == AreaMm2 {
                        shape["areaM2"].as_f64().ok_or("missing surface area")? * 1e6
                    } else {
                        shape["volumeM3"].as_f64().ok_or_else(|| {
                            format!(
                                "volume needs a closed, consistently oriented solid for {:?}",
                                m.name
                            )
                        })? * 1e9
                    };
                }
                if matches!(c.metric, MassG | Cost) {
                    sum *= request.density_gcm3.ok_or("supply densityGcm3")? / 1000.;
                    if c.metric == Cost {
                        sum *= request.cost_per_kg.ok_or("supply costPerKg")? / 1000.;
                    }
                }
                sum
            }
            SafetyFactor | MaxDeflectionMm | PeakStressMpa | BeamMassG => {
                let reading = match c.metric {
                    SafetyFactor => &self.beam["safetyFactor"],
                    MaxDeflectionMm => &self.beam["maxDeflectionMm"],
                    PeakStressMpa => &self.beam["criticalSection"]["vonMisesMpa"],
                    _ => &self.beam["massG"],
                };
                reading
                    .as_f64()
                    .ok_or("beam result outside numeric range")?
            }
            ClearanceMm | InterferencePairs => unreachable!("validated selectors"),
        };
        if n.is_finite() {
            Ok(n)
        } else {
            Err("measurement overflow".into())
        }
    }
}

fn closed(report: &Value) -> Result<(), Fault> {
    if report["surfaceOnly"]
        .as_array()
        .is_some_and(|v| !v.is_empty())
    {
        return Err("solid clearance needs closed, consistently oriented parts".into());
    }
    Ok(())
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
