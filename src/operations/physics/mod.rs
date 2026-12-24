//! Bounded engineering models. All mesh connectivity, boundary conditions
//! and constitutive data come from the caller, never from a scene heuristic.
mod dynamics;
mod fluid;
pub(super) mod linear;
mod thermal;
mod truss;

use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Fault>;

struct Solver {
    name: &'static str,
    description: &'static str,
    properties: Value,
    required: &'static [&'static str],
    example: Value,
    solve: fn(Value) -> Result<Value>,
}

fn solvers() -> &'static [Solver; 4] {
    static SOLVERS: std::sync::LazyLock<[Solver; 4]> = std::sync::LazyLock::new(|| {
        [
            truss::solver(),
            thermal::solver(),
            fluid::solver(),
            dynamics::solver(),
        ]
    });
    &SOLVERS
}

pub(super) fn descriptors() -> Vec<Value> {
    solvers()
        .iter()
        .map(|s| {
            let mut schema = tool(s.name, s.description, s.properties.clone(), s.required);
            schema["inputSchema"]["examples"] = json!([s.example]);
            schema
        })
        .collect()
}

// Avoid rejecting a result exactly at a supplied limit because of roundoff
// from a matrix solve or unit conversion.
fn exceeds(value: f64, limit: f64) -> bool {
    value - limit > 64. * f64::EPSILON * limit.abs().max(1.)
}

fn number(min: f64, max: f64) -> Value {
    json!({"type":"number","minimum":min,"maximum":max})
}

fn rows(min: usize, max: usize, properties: Value, required: &[&str]) -> Value {
    json!({"type":"array","minItems":min,"maxItems":max,"items":{
        "type":"object","additionalProperties":false,"properties":properties,"required":required
    }})
}

fn index() -> Value {
    json!({"type":"integer","minimum":0,"description":"Zero-based index in nodes."})
}

// Use the published bounds before deserializing or allocating solver matrices.
// Serde enforces the required fields, scalar types, tuple lengths and unknown keys.
fn bounds(schema: &Value, value: &Value, key: &str) -> Result<()> {
    match schema["type"].as_str() {
        Some("array") => {
            let items = value
                .as_array()
                .ok_or_else(|| format!("{key} must be an array"))?;
            let min = schema["minItems"].as_u64().unwrap();
            let max = schema["maxItems"].as_u64().unwrap();
            if !(min..=max).contains(&(items.len() as u64)) {
                return Err(format!("{key} must have {min} to {max} entries").into());
            }
            for (i, v) in items.iter().enumerate() {
                bounds(&schema["items"], v, &format!("{key}[{i}]"))?;
            }
        }
        Some("object") => {
            if !value.is_object() {
                return Err(format!("expected an object at {key}").into());
            }
            for (field, part) in schema["properties"].as_object().unwrap() {
                if let Some(sub) = value.get(field) {
                    bounds(part, sub, &format!("{key}.{field}"))?;
                }
            }
        }
        Some("number") => {
            let min = schema["minimum"].as_f64().unwrap();
            let max = schema["maximum"].as_f64().unwrap();
            if !value.as_f64().is_some_and(|v| (min..=max).contains(&v)) {
                return Err(format!("{key} must be a number in {min}..={max}").into());
            }
        }
        _ if value.is_null() => return Err(format!("{key} cannot be null").into()),
        _ => {}
    }
    Ok(())
}

pub(super) fn run(_: &Session, op: &str, args: Value) -> Result<Value> {
    let solver = solvers()
        .iter()
        .find(|s| s.name == op)
        .ok_or("unknown physics tool")?;
    for (key, schema) in solver.properties.as_object().unwrap() {
        if let Some(value) = args.get(key) {
            bounds(schema, value, key)?;
        }
    }
    (solver.solve)(args)
}
