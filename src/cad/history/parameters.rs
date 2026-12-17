//! Validate dimensional relations and identify parameter dependencies.
use super::{valid_name, Fault};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Constraint {
    label: String,
    left: f64,
    op: String,
    right: f64,
}

pub(super) fn constraints(values: &Value) -> Result<(), Fault> {
    for raw in values.as_array().ok_or("expected constraints array")? {
        if !raw.is_object() {
            return Err("expected a constraint object".into());
        }
        let c: Constraint = serde_json::from_value(raw.clone())?;
        if !valid_name(&c.label) {
            return Err("constraint requires a nonempty label of at most 128 bytes".into());
        }
        // Absorb arithmetic round-off, e.g. 0.1 + 0.2 == 0.3. This is
        // independent of manufacturing allowances or mesh deflection.
        let equal = (c.left - c.right).abs() <= 1e-12 * c.left.abs().max(c.right.abs()).max(1.);
        let pass = match c.op.as_str() {
            ">" => !equal && c.left > c.right,
            "<" => !equal && c.left < c.right,
            "<=" => equal || c.left < c.right,
            ">=" => equal || c.left > c.right,
            "==" => equal,
            _ => return Err(format!("unknown constraint operator {:?}", c.op).into()),
        };
        if !pass {
            return Err(Fault {
                code: "dimension_constraint".into(),
                message: format!(
                    "constraint {:?} failed: {} {} {}",
                    c.label, c.left, c.op, c.right
                ),
                report: Some(raw.clone()),
            });
        }
    }
    Ok(())
}

pub(super) fn parameter_refs<'a>(value: &'a Value, refs: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(s) if s.starts_with('$') && !s.starts_with("$$") => {
            refs.insert(&s[1..]);
        }
        Value::Object(o) => o.values().for_each(|v| parameter_refs(v, refs)),
        Value::Array(a) => a.iter().for_each(|v| parameter_refs(v, refs)),
        _ => {}
    }
}
