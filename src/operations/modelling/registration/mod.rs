//! Infer a single rigid placement from paired world landmarks, then test
//! independent samples against the actual proposed and exported geometry.
mod schema;
mod solve;
mod verify;

use super::{
    arg, candidate, geometry::Linear, input_scene, optional, Edit, Fault, Result, Session, V,
};
use crate::model::{
    math::{scale, sub, within_tolerance},
    Unit,
};
pub(in crate::operations) use schema::descriptors;
use serde::Deserialize;
use serde_json::{json, Value};
use solve::Pose;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    source: V,
    target: V,
}

fn normalize(args: &Value, factor: f64) -> Result<Vec<Pair>> {
    let mut pairs: Vec<Pair> = arg(args, "pairs")?;
    if !(3..=512).contains(&pairs.len()) {
        return Err("expected 3 to 512 landmark pairs".into());
    }
    for pair in &mut pairs {
        for x in pair.source.iter_mut().chain(&mut pair.target) {
            let metres = *x * factor;
            if x.abs() > 1e9 || (*x != 0. && metres == 0.) {
                return Err("landmark coordinate outside bounds".into());
            }
            *x = metres;
        }
    }
    Ok(pairs)
}

fn residuals(pairs: &[Pair], pose: Pose, tolerance: f64) -> Value {
    let mut worst = 0;
    let mut outside = 0;
    let mut errors = Vec::with_capacity(pairs.len());
    let mut sum2 = 0.;
    for (i, pair) in pairs.iter().enumerate() {
        let fitted = pose.point(pair.source);
        let [x, y, z] = sub(fitted, pair.target);
        let error = x.hypot(y).hypot(z);
        if i == 0 || error > errors[worst] {
            worst = i;
        }
        if !within_tolerance(fitted, pair.target, error, tolerance) {
            outside += 1;
        }
        errors.push(error);
        sum2 += error * error;
    }
    let p = &pairs[worst];
    let fitted = pose.point(p.source);
    json!({
        "pass":outside==0,"pointCount":pairs.len(),"outsideTolerance":outside,
        "maxErrorMm":errors[worst]*1000.,"rmsErrorMm":(sum2 / pairs.len() as f64).sqrt()*1000.,
        "errorsMm":errors.into_iter().map(|v|v*1000.).collect::<Vec<_>>(),
        "worst":{"index":worst,"targetMm":scale(p.target,1000.),
            "fittedMm":scale(fitted,1000.),"deltaMm":scale(sub(fitted,p.target),1000.)}
    })
}

pub(in crate::operations) fn run(s: &Session, _: &str, mut args: Value) -> Result<Value> {
    let factor = optional(&args, "unit", Unit::M)?.metres();
    let tolerance = arg::<f64>(&args, "tolerance")? * factor;
    if tolerance <= 0. || tolerance > 1e9 {
        return Err("tolerance must be positive and at most 1e9 metres".into());
    }
    let pairs = normalize(&args, factor)?;
    let pose = solve::solve(&pairs)?;
    let fit = residuals(&pairs, pose, tolerance);
    let supplied = input_scene(&mut args)?;
    let mut edit = Edit::new(supplied.as_ref().unwrap_or(s), &args)?;
    let mut selected = Vec::new();
    let rotation = Linear::from_rotation(pose.rotation);
    for &i in &edit.selected {
        let part = &mut edit.scene.parts[i];
        selected.push(part.name.clone());
        rotation.apply(part, edit.meshes[i], &mut edit.baked)?;
        // Retain measured coordinates when the part is packed independently
        // of the reference assembly or its original native shape.
        part.material
            .get_or_insert_with(Default::default)
            .keep_positions = true;
    }
    edit.shift(pose.translation);
    let (scene, checked) = candidate(edit.scene)?;
    let checkpoints = optional(&args, "checkpoints", Vec::new())?;
    let surfaces = verify::verify(&checked, &selected, checkpoints, factor, tolerance)?;
    let pass = fit["pass"] == true && surfaces.iter().all(|v| v["pass"] == true);
    let mut result = json!({"pass":pass,"report":{
        "rotation":pose.rotation,"translationMm":scale(pose.translation,1000.),
        "toleranceMm":tolerance*1000., "parts":selected,"fit":fit,"surfaces":surfaces
    }});
    if pass {
        result["scene"] = scene;
        result["bakedParts"] = json!(edit.baked);
    }
    Ok(result)
}
