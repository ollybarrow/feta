//! Read-only, geometry-linked static beam checks shared by both transports.
mod assessment;
mod beam;
mod material;
mod section;

use super::{tool, Fault};
use crate::session::Session;
use assessment::{assess, stresses, Check};
use beam::{Load, Support};
use material::Material;
use section::{Axis, Bar};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(super) fn descriptors() -> Vec<Value> {
    let axis = json!({"type":"string","enum":["x","y","z"]});
    let mut common = json!({
        "part":{"type":"string","description":"Slender solid box in the current scene. Span must be at least ten times its width and depth."},
        "spanAxis":axis,
        "loadAxis":axis,
        "support":{"type":"string","enum":["fixed_min","fixed_max","simply_supported","fixed_both"]},
        "loads":{"type":"array","minItems":1,"maxItems":16,"items":{
            "type":"object","additionalProperties":false,"required":["at","forceN"],"properties":{
                "at":{"type":"number","minimum":0,"maximum":1,"description":"Fraction from minimum to maximum span coordinate."},
                "forceN":{"type":"number","description":"Signed transverse point force in N along loadAxis."}
            }
        }},
        "safetyFactor":{"type":"number","minimum":1,"maximum":1000,"default":2},
        "maxDeflectionMm":{"type":"number","exclusiveMinimum":0},
        "maxMassG":{"type":"number","exclusiveMinimum":0}
    });
    let base = ["part", "spanAxis", "loadAxis", "support", "loads"];
    let mut single = common.clone();
    single["material"] = material::schema();
    let mut required = base.to_vec();
    required.push("material");
    common["materials"] = json!({"type":"array","items":material::schema(),"minItems":1,"maxItems":16,"description":"Defaults to every preset."});
    common["objective"] =
        json!({"type":"string","enum":["min_mass","min_deflection"],"default":"min_mass"});
    vec![
        tool("simulate_load","Estimate static transverse stress, reactions and deflection of one slender rectangular beam under point loads. Linear isotropic solid only.",single.clone(),&required),
        tool("find_weak_points","Rank critical beam sections by equivalent stress and locate their centres in world metres. Same assumptions as simulate_load.",single,&required),
        tool("suggest_material","Rank materials by mass or deflection for a loaded beam, checking strength, mass and stiffness limits. Presets are illustrative.",common,&base),
    ]
}

#[derive(Deserialize, Serialize, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum Objective {
    #[default]
    MinMass,
    MinDeflection,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Request {
    part: String,
    span_axis: Axis,
    load_axis: Axis,
    support: Support,
    loads: Vec<Load>,
    material: Option<Value>,
    materials: Option<Vec<Value>>,
    objective: Option<Objective>,
    #[serde(default = "default_factor")]
    safety_factor: f64,
    max_deflection_mm: Option<f64>,
    max_mass_g: Option<f64>,
}

fn default_factor() -> f64 {
    2.
}

fn candidates(req: &mut Request) -> Result<Vec<Material>, String> {
    let values = req.materials.take().unwrap_or_else(material::presets);
    if !(1..=16).contains(&values.len()) {
        return Err("supply 1 to 16 materials or omit materials to compare all presets".into());
    }
    let mut names = BTreeSet::new();
    values
        .into_iter()
        .map(|v| {
            let m = Material::parse(v)?;
            if !names.insert(m.name.to_lowercase()) {
                return Err(format!("duplicate material {:?}", m.name));
            }
            Ok(m)
        })
        .collect()
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    if args["loads"]
        .as_array()
        .is_some_and(|loads| loads.iter().any(|v| !v.is_object()))
    {
        return Err("loads must contain objects with at and forceN".into());
    }
    let mut req: Request = serde_json::from_value(args)?;
    if !(1.0..=1000.).contains(&req.safety_factor)
        || req.max_deflection_mm.is_some_and(|x| x <= 0.)
        || req.max_mass_g.is_some_and(|x| x <= 0.)
    {
        return Err(
            "safetyFactor must be 1..1000 and maxDeflectionMm and maxMassG must be positive".into(),
        );
    }
    let bar = Bar::from_part(s, &req)?;
    let solution = beam::solve(req.support, &req.loads)?;
    let sections = stresses(&bar, &solution);
    let peak = &sections[0];
    let mut out = json!({
        "part":req.part,"model":"euler_bernoulli",
        "limits":"One slender, homogeneous, isotropic solid beam. Small static bending only. Excludes self-weight, local contact stress, joints, buckling, creep and print anisotropy. Verify preset properties before use.",
        "spanAxis":req.span_axis,"loadAxis":req.load_axis,"support":req.support,"loads":req.loads,
        "section":{"source":bar.source,"spanMm":bar.length,"widthMm":bar.width,"depthMm":bar.depth,"inertiaMm4":bar.inertia()},
        "targets":{"safetyFactor":req.safety_factor,"maxDeflectionMm":req.max_deflection_mm,"maxMassG":req.max_mass_g},
        "criticalSection":peak,
        "peakDeflectionAt":solution.peak_at,
        "reactions":[
            {"at":0,"forceN":solution.reactions[0],"momentNMm":solution.reactions[1]*bar.length},
            {"at":1,"forceN":solution.reactions[2],"momentNMm":solution.reactions[3]*bar.length}
        ],
    });
    if op == "suggest_material" {
        let objective = req.objective.unwrap_or_default();
        let mut rows: Vec<_> = candidates(&mut req)?
            .into_iter()
            .map(|m| assess(&req, &bar, &solution, peak, m))
            .collect();
        let score = |row: &Check| match objective {
            Objective::MinMass => row.mass_g,
            Objective::MinDeflection => row.max_deflection_mm,
        };
        rows.sort_by(|a, b| {
            b.pass
                .cmp(&a.pass)
                .then_with(|| score(a).total_cmp(&score(b)))
                .then_with(|| a.material.name.cmp(&b.material.name))
        });
        out["objective"] = json!(objective);
        out["pass"] = json!(rows[0].pass);
        out["recommended"] = json!(rows[0].pass.then_some(&rows[0].material.name));
        out["candidates"] = json!(rows);
    } else {
        let m = Material::parse(req.material.take().ok_or("select a material")?)?;
        let check = assess(&req, &bar, &solution, peak, m);
        let advice:Vec<_>=check.failures.iter().map(|issue| match *issue {
            "strength" if peak.critical_fibres=="neutral_axis"=>"Increase section area or reduce transverse shear at the critical section.",
            "strength"=>"Increase section depth along loadAxis or shorten the moment arm.",
            "deflection"=>"Increase bending stiffness with a deeper section or a larger Young's modulus.",
            "mass"=>"Compare lower density materials and recheck stiffness and strength.",
            _=>"Predicted deformation exceeds the linear model limits. Review with a nonlinear solver."
        }).collect();
        out["advice"] = json!(advice);
        if let Value::Object(fields) = serde_json::to_value(check)? {
            out.as_object_mut().unwrap().extend(fields);
        }
        if op == "find_weak_points" {
            out["weakPoints"] = json!(sections);
        }
    }
    Ok(out)
}
