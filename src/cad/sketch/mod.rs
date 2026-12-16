//! Resolve named points in sketch coordinates before schema validation. The
//! authored guesses and relations stay in the design for subsequent rebuilds.
mod numeric;
mod rules;

use super::Fault;
use crate::model::valid_name;
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Points = BTreeMap<String, [f64; 2]>;

fn point(points: &Points, key: &Value) -> Result<[f64; 2], String> {
    let name = key.as_str().ok_or("expected a sketch point name")?;
    points
        .get(name)
        .copied()
        .ok_or_else(|| format!("unknown sketch point {name:?}"))
}

// Replace just the named references. Ordinary analytic profiles may be mixed
// with solved ones, e.g. a fixed outer circle and a movable bolt pattern.
fn expand(profile: &mut Value, points: &Points) -> Result<bool, String> {
    let obj = profile
        .as_object_mut()
        .ok_or("expected a sketch profile object")?;
    if let Some(names) = obj.remove("points") {
        if obj.contains_key("points_mm")
            || obj.get("type").and_then(Value::as_str) != Some("polygon")
        {
            return Err("points needs a polygon without points_mm".into());
        }
        let names = names.as_array().ok_or("expected an array of point names")?;
        let vertices = names
            .iter()
            .map(|p| point(points, p))
            .collect::<Result<Vec<_>, _>>()?;
        obj.insert("points_mm".into(), json!(vertices));
        return Ok(true);
    }
    if let Some(name) = obj.remove("center") {
        if obj.contains_key("center_mm") {
            return Err("choose one of center and center_mm".into());
        }
        let [u, v] = point(points, &name)?;
        obj.insert("center_mm".into(), json!([u, v]));
        if let Some(rim) = obj.remove("rim") {
            if obj.contains_key("radius_mm")
                || obj.get("type").and_then(Value::as_str) != Some("circle")
            {
                return Err("rim needs a circle with a named center and no radius_mm".into());
            }
            let [x, y] = point(points, &rim)?;
            obj.insert("radius_mm".into(), json!((x - u).hypot(y - v)));
        }
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn resolve(feature: &mut Value) -> Result<Option<Value>, Fault> {
    if feature["op"] != "sketch" || feature.get("points_mm").is_none() {
        return Ok(None);
    }
    let fields = feature.as_object_mut().ok_or("expected a sketch object")?;
    let seeds = fields.remove("points_mm").unwrap();
    if !seeds.is_object() {
        return Err("sketch points_mm must map point names to [u,v] guesses".into());
    }
    let mut points: Points = serde_json::from_value(seeds)?;
    if !(1..=64).contains(&points.len()) {
        return Err("expected 1 to 64 named sketch points".into());
    }
    let mut indices = BTreeMap::new();
    let mut seed = Vec::with_capacity(2 * points.len());
    for (i, (name, uv)) in points.iter().enumerate() {
        if !valid_name(name) || name.starts_with('$') {
            return Err(format!("invalid sketch point name {name:?}").into());
        }
        indices.insert(name.clone(), i);
        seed.extend_from_slice(uv);
    }
    let strict = fields
        .remove("require_fully_constrained")
        .map(serde_json::from_value::<bool>)
        .transpose()?
        .unwrap_or(false);
    let rules = rules::Rules::parse(fields.remove("constraints").unwrap_or(json!([])), &indices)?;
    let result = numeric::solve(seed, &rules)?;
    for (uv, xy) in points.values_mut().zip(result.x.chunks_exact(2)) {
        *uv = [xy[0], xy[1]];
    }
    let residual = result.residuals.iter().map(|v| v.abs()).fold(0., f64::max);
    let dof = result.x.len() - result.rank;
    let conflict = residual > numeric::TOLERANCE;
    let status = if conflict {
        "conflict"
    } else if dof == 0 {
        "fully_constrained"
    } else {
        "underconstrained"
    };
    let constraints = rules.report(&result.residuals);
    let report = json!({"status":status,"points_mm":points,"degrees_of_freedom":dof,
        "rank":result.rank,"redundant_equations":result.residuals.len()-result.rank,
        "iterations":result.iterations,"max_residual":residual,"tolerance":numeric::TOLERANCE,
        "constraints":constraints});
    if conflict || (strict && dof > 0) {
        let message = if conflict {
            let failed: Vec<_> = constraints
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| {
                    r["residual"]
                        .as_f64()
                        .is_some_and(|n| n > numeric::TOLERANCE)
                })
                .filter_map(|r| r["label"].as_str())
                .collect();
            format!("sketch did not converge, check conflicting constraints {failed:?} (maximum residual {residual:.3e})")
        } else {
            format!("underconstrained sketch has {dof} remaining degrees of freedom")
        };
        return Err(Fault {
            code: format!("sketch_{status}"),
            message,
            report: Some(report),
        });
    }
    let mut used = expand(&mut feature["profile"], &points)?;
    if let Some(holes) = feature.get_mut("holes").and_then(Value::as_array_mut) {
        for (i, hole) in holes.iter_mut().enumerate() {
            used |= expand(hole, &points).map_err(|e| format!("holes[{i}]: {e}"))?;
        }
    }
    if !used {
        return Err("connect named sketch points to a profile or hole via points or center".into());
    }
    Ok(Some(report))
}
