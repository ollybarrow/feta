//! Convert dimensioned or resolved sketch contours into a reusable scene part.
mod schema;
pub(super) use schema::descriptors;

use super::{required, spatial, Fault, Session};
use crate::model::{
    self,
    math::{scale, V},
    Part,
};
use serde_json::{json, Map, Value};

// Only the public millimetre spellings cross the boundary. The native shape
// checks variant-specific fields and dimensions and handles unit conversion.
fn contour(input: Value) -> Result<Value, Fault> {
    let Value::Object(fields) = input else {
        return Err("expected a contour object".into());
    };
    if !fields.get("type").is_some_and(Value::is_string) {
        return Err("contour type must be a string".into());
    }
    if fields
        .get("points_mm")
        .and_then(Value::as_array)
        .is_some_and(|p| p.len() > 4096)
    {
        return Err("polygon accepts at most 4096 points".into());
    }
    let mut shape = Map::new();
    for (key, value) in fields {
        if value.is_null() {
            return Err(format!("contour field {key:?} cannot be null").into());
        }
        let native = match key.as_str() {
            "type" | "angle_deg" => key.as_str(),
            "center_mm" | "size_mm" | "radius_mm" | "width_mm" | "length_mm" | "points_mm" => {
                key.trim_end_matches("_mm")
            }
            _ => return Err(format!("unexpected contour field {key:?}").into()),
        };
        shape.insert(native.to_owned(), value);
    }
    Ok(Value::Object(shape))
}

fn sketch(mut fields: Map<String, Value>) -> Result<Map<String, Value>, Fault> {
    let Some(input) = fields.remove("sketch") else {
        return Ok(fields);
    };
    if !fields.is_empty() {
        return Err("sketch cannot be combined with profile, holes, plane or origin_mm".into());
    }
    let Value::Object(mut resolved) = input else {
        return Err("sketch must be an object".into());
    };
    if let Some(id) = resolved.remove("id") {
        if !id.as_str().is_some_and(model::valid_name) {
            return Err("invalid sketch id".into());
        }
    }
    if resolved.remove("op").is_some_and(|op| op != "sketch") {
        return Err("expected a resolved sketch feature".into());
    }
    if resolved
        .remove("suppressed")
        .is_some_and(|flag| flag != false)
    {
        return Err("sketch suppressed must be false".into());
    }
    Ok(resolved)
}

pub(super) fn run(_: &Session, _: &str, args: Value) -> Result<Value, Fault> {
    let Value::Object(mut args) = args else {
        return Err("expected an argument object".into());
    };
    let name: String = required(&mut args, "name")?;
    let distance: f64 = required(&mut args, "distance_mm")?;
    let tolerance = args.remove("tolerance_mm").unwrap_or(json!(0.01));
    if distance == 0. {
        return Err("distance_mm must be nonzero".into());
    }
    if !tolerance.as_f64().is_some_and(|t| t > 0.) {
        return Err("tolerance_mm must be positive".into());
    }

    let mut fields = sketch(args)?;
    let profile = contour(fields.remove("profile").ok_or("supply profile or sketch")?)?;
    let holes = fields.remove("holes").unwrap_or(json!([]));
    let Value::Array(holes) = holes else {
        return Err("holes must be an array of contours".into());
    };
    if holes.len() > 256 {
        return Err("expected at most 256 holes".into());
    }
    let holes = holes
        .into_iter()
        .map(contour)
        .collect::<Result<Vec<_>, _>>()?;
    let plane = fields.remove("plane").unwrap_or(json!("xy"));
    if !matches!(plane.as_str(), Some("xy" | "xz" | "yz")) {
        return Err("plane must be xy, xz or yz".into());
    }
    let origin = fields.remove("origin_mm").unwrap_or(json!([0, 0, 0]));
    if let Some(key) = fields.keys().next() {
        return Err(format!("unexpected sketch field {key:?}").into());
    }
    let part: Part = serde_json::from_value(json!({
        "name":name,"unit":"mm","shape":{
            "type":"profile_extrusion","plane":plane,"origin":origin,
            "distance":distance,"tolerance":tolerance,"profile":profile,"holes":holes
        }
    }))?;
    let mesh = model::generate(&part)?;
    let report = spatial::inspect(&mesh);
    let volume = report["volumeM3"]
        .as_f64()
        .ok_or("extrusion did not form a closed oriented solid")?;
    let area = report["areaM2"].as_f64().ok_or("invalid extrusion area")?;
    let bounds: [V; 2] = serde_json::from_value(report["bounds"].clone())?;
    Ok(json!({"part":part,"measurements":{
        "vertices":mesh.positions.len(),"triangles":mesh.indices.len()/3,
        "holeCount":holes.len(),"watertight":report["watertight"],
        "volumeMm3":volume*1e9,"areaMm2":area*1e6,"boundsMm":bounds.map(|p| scale(p,1000.))
    }}))
}
