//! Printing calculations use millimetres, seconds, grams and explicit material
//! data. They do not talk to a printer or change machine settings.
mod coupons;
mod deposition;
mod materials;
mod planning;

use super::{tool, Fault};
use crate::{protocol, session::Session};
use serde_json::{json, Value};

struct Field(&'static str, Value, Value);

fn range(name: &'static str, example: f64, min: f64, max: f64) -> Field {
    Field(
        name,
        json!(example),
        json!({"type":"number","minimum":min,"maximum":max}),
    )
}

fn positive(name: &'static str, example: f64) -> Field {
    range(name, example, 0.000001, 1e9)
}

fn nonnegative(name: &'static str, example: f64) -> Field {
    range(name, example, 0., 1e9)
}

fn count(name: &'static str, example: u32, min: u32, max: u32) -> Field {
    Field(
        name,
        json!(example),
        json!({"type":"integer","minimum":min,"maximum":max}),
    )
}

fn measurements(name: &'static str, example: &[f64]) -> Field {
    Field(
        name,
        json!(example),
        json!({"type":"array","minItems":2,"maxItems":256,
        "items":{"type":"number","minimum":0.000001,"maximum":1e6}}),
    )
}

fn spec(name: &str, description: &str, fields: &[Field]) -> Value {
    let mut properties = json!({});
    let mut example = json!({});
    let mut required = Vec::new();
    for Field(key, value, schema) in fields {
        properties[*key] = schema.clone();
        example[*key] = value.clone();
        required.push(*key);
    }
    let mut descriptor = tool(name, description, properties, &required);
    descriptor["inputSchema"]["examples"] = json!([example]);
    descriptor
}

pub(super) fn descriptors() -> Vec<Value> {
    let mut tools = materials::specs();
    tools.extend(deposition::specs());
    tools.extend(planning::specs());
    tools.extend(coupons::specs());
    tools
}

fn check(key: &str, v: &Value, schema: &Value) -> Result<(), Fault> {
    if let Some(rows) = v.as_array() {
        if !(schema["minItems"].as_u64().unwrap()..=schema["maxItems"].as_u64().unwrap())
            .contains(&(rows.len() as u64))
        {
            return Err(format!("{key} needs 2 to 256 readings").into());
        }
        for item in rows {
            if !item.is_number() {
                return Err(format!("{key} must contain numbers").into());
            }
            check(key, item, &schema["items"])?;
        }
    } else {
        let bounds = schema["minimum"].as_f64().unwrap()..=schema["maximum"].as_f64().unwrap();
        if !v.as_f64().is_some_and(|n| bounds.contains(&n)) {
            return Err(format!("{key} must be in {bounds:?}").into());
        }
    }
    Ok(())
}

fn bead(width: f64, height: f64) -> Result<f64, Fault> {
    if height > width {
        return Err("layerMm cannot exceed lineWidthMm for a flattened bead".into());
    }
    Ok(height * (width - height) + std::f64::consts::FRAC_PI_4 * height * height)
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    // Top-level names, types and required fields are checked by operations::run.
    let schema = &protocol::descriptor(op).unwrap()["inputSchema"]["properties"];
    for (key, v) in args.as_object().unwrap() {
        check(key, v, &schema[key])?;
    }
    match op {
        "print_flow_limit"
        | "print_extrusion_length"
        | "print_spool_remaining"
        | "print_extruder_steps"
        | "print_flow_calibration"
        | "print_axis_calibration"
        | "print_shrink_compensation"
        | "print_fit_allowance" => materials::calculate(op, &args),
        "print_wall_paths"
        | "print_layer_schedule"
        | "print_stair_step"
        | "print_overhang"
        | "print_bridge_layout"
        | "print_infill_spacing"
        | "print_brim"
        | "print_acceleration_time" => deposition::calculate(op, &args),
        "print_bridge_coupon" | "print_hole_gauge" | "print_thin_wall_coupon" => {
            coupons::build(s, op, &args)
        }
        _ => planning::calculate(op, &args),
    }
}
