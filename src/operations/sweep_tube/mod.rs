//! One open-bore tube with tangent circular bends and a developed length.
mod mesh;
mod path;
mod precision;
mod schema;
pub(super) use schema::descriptors;

use super::{spatial, Fault, Session};
use crate::model::{
    self,
    math::{scale, V},
    MeshBuffer, Part, Shape, Surface,
};
use precision::Budget;
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    name: String,
    path_mm: Vec<V>,
    outside_mm: f64,
    wall_mm: f64,
    bend_radius_mm: Option<f64>,
    bend_radii_mm: Option<Vec<f64>>,
    tolerance_mm: Option<f64>,
}

pub(super) fn run(_: &Session, _: &str, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let points = req.path_mm;
    if !model::valid_name(&req.name) {
        return Err("provide a valid part name of 1 to 128 bytes".into());
    }
    if !(2..=128).contains(&points.len()) || points.iter().flatten().any(|v| v.abs() > 1e9) {
        return Err("path_mm requires 2 to 128 points within ±1e9 mm".into());
    }
    let count = points.len() - 2;
    let radii = match (req.bend_radius_mm, req.bend_radii_mm) {
        (None, None) if count == 0 => vec![],
        (Some(radius), None) if count > 0 => vec![radius; count],
        (None, Some(r)) if r.len() == count && count > 0 => r,
        _ if count == 0 => return Err("omit both bend fields for a straight tube".into()),
        _ => return Err("use bend_radius_mm or one bend_radii_mm entry per corner".into()),
    };
    let outer = req.outside_mm / 2.;
    let inner = outer - req.wall_mm;
    let tolerance = req.tolerance_mm.unwrap_or(0.05);
    if !(0. < inner && inner < outer && req.outside_mm <= 1e9 && tolerance > 0. && tolerance <= 1e9)
    {
        return Err("use positive tolerance_mm and outside_mm up to 1e9, and wall_mm below half the diameter".into());
    }
    if radii.iter().any(|&r| r <= outer || r > 1e9) {
        return Err("each centerline bend radius must exceed half the outside diameter and be at most 1e9 mm".into());
    }
    let mut budget = Budget::new(&points, &radii, outer, tolerance)?;
    // Check the shortest bore edge as well as the wall thickness. Rounding
    // a small bore far from the origin can fold an edge without a bad weld.
    let half_edge = inner * (PI / budget.sides as f64).sin();
    if req.wall_mm <= 2. * budget.rounding || half_edge <= budget.rounding {
        return Err(
            "wall or bore below position precision, move the tube closer to the origin".into(),
        );
    }
    let route = path::build(&points, &radii, &mut budget)?;
    let mesh = mesh::build(&route.stations, budget.sides, outer, inner)?;
    let part = Part {
        name: req.name,
        color: None,
        material: Some(Surface {
            keep_positions: true,
            ..Default::default()
        }),
        shape: Shape::MeshBuffer(MeshBuffer::encode(&mesh, [0.; 3])?),
    };
    // Inspect the same decoded part a client will adopt with put.
    let generated = model::generate(&part)?;
    let report = spatial::inspect(&generated);
    let volume = report["volumeM3"]
        .as_f64()
        .ok_or("tube did not form a closed oriented wall")?;
    if report["topology"]["components"] != 1
        || report["weldedVertices"] != generated.indices.len() / 6
    {
        return Err("expected one connected wall with an open bore".into());
    }
    let bounds: [V; 2] = serde_json::from_value(report["bounds"].clone())?;
    let bound = budget.bound();
    if bound > tolerance {
        return Err("could not meet tolerance_mm at this position".into());
    }
    Ok(json!({"part":part,"measurements":{
        "centerlineMm":route.length,"straightsMm":route.straights,"bends":route.bends,
        "outsideMm":req.outside_mm,"wallMm":req.wall_mm,"boreMm":2.*inner,
        "volumeMm3":volume*1e9,"analyticVolumeMm3":PI*req.wall_mm*(outer+inner)*route.length,
        "watertight":report["watertight"],"boundsMm":bounds.map(|p|scale(p,1000.)),
        "triangles":report["triangles"],"segments":budget.sides,"rings":route.stations.len(),
        "toleranceMm":tolerance,"errorBoundMm":bound,"roundingBoundMm":budget.rounding
    }}))
}
