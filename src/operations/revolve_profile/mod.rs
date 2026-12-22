//! Compile a dimensioned meridian and tangent rounds into a native lathe.
mod precision;
mod schema;
mod section;
mod topology;
pub(super) use schema::descriptors;

use super::{spatial, Fault, Session};
use crate::model::{
    self,
    math::{scale, unit, V},
    Part,
};
use precision::Budget;
use serde::Deserialize;
use serde_json::{json, Value};

type P = [f64; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    name: String,
    profile_mm: Vec<P>,
    fillets_mm: Option<Vec<f64>>,
    tolerance_mm: Option<f64>,
    axis: Option<V>,
    #[serde(default)]
    origin_mm: V,
}

pub(super) fn run(_: &Session, _: &str, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let p = req.profile_mm;
    if !(3..=1024).contains(&p.len())
        || p.iter()
            .any(|[x, r]| x.abs() > 1e9 || !(0.0..=1e9).contains(r))
    {
        return Err(
            "provide 3 to 1024 [station,radius] pairs within ±1e9 mm with nonnegative radii".into(),
        );
    }
    let radii = req.fillets_mm.unwrap_or_else(|| vec![0.; p.len()]);
    if radii.len() != p.len() || radii.iter().any(|r| !(0.0..=1e9).contains(r)) {
        return Err("fillets_mm requires one radius in 0..=1e9 per profile point".into());
    }
    let tolerance = req.tolerance_mm.unwrap_or(0.01);
    let axis = req.axis.unwrap_or([0., 1., 0.]);
    if !(0. < tolerance && tolerance <= 1e9) || req.origin_mm.iter().any(|x| x.abs() > 1e9) {
        return Err("tolerance_mm must be positive and all dimensions within ±1e9 mm".into());
    }
    if unit(axis).is_none() || axis.iter().all(|x| x.abs() < f64::MIN_POSITIVE) {
        return Err("axis must have a finite nonzero length".into());
    }
    let budget = Budget::new(&p, &radii, req.origin_mm, tolerance)?;
    let section = section::build(&p, &radii, &budget)?;
    let error = section.error + budget.ring + budget.rounding;
    if error > tolerance {
        return Err("could not meet tolerance_mm within the native lathe limits".into());
    }
    let part: Part = serde_json::from_value(json!({
        "name":req.name,"unit":"mm","material":{"keep_positions":true},
        "shape":{"type":"lathe","axis":axis,"origin":req.origin_mm,
            "profile":section.points,"segments":budget.segments,"closed":section.closed}
    }))?;
    let mesh = model::generate(&part)?;
    let report = spatial::inspect(&mesh);
    let volume = report["volumeM3"]
        .as_f64()
        .ok_or("revolution did not form a closed oriented solid")?;
    let area = report["areaM2"].as_f64().ok_or("invalid surface area")?;
    let bounds: [V; 2] = serde_json::from_value(report["bounds"].clone())?;
    Ok(json!({"part":part,"measurements":{
        "vertices":mesh.positions.len(),"triangles":mesh.indices.len()/3,
        "profilePoints":section.points.len(),"segments":budget.segments,
        "watertight":report["watertight"],"volumeMm3":volume*1e9,"areaMm2":area*1e6,
        "boundsMm":bounds.map(|p| scale(p,1000.)),
        "toleranceMm":tolerance,"errorBoundMm":error,
        "ringErrorMm":budget.ring,"profileErrorMm":section.error,"roundingBoundMm":budget.rounding
    }}))
}
