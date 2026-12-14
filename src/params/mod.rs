//! Resolve numeric parameter dependencies in an otherwise ordinary Feta plan.
mod constraints;
mod dimensions;
mod operators;
#[cfg(test)]
mod tests;

use crate::project::{self, Snapshot};
pub use dimensions::apply;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Values = BTreeMap<String, f64>;
const MAX_DEPTH: usize = 64;

/// Build a portable static variant without mutating the input scene.
pub fn variant(
    source: &Snapshot,
    plan: &Value,
    overrides: &Values,
) -> Result<(Snapshot, Values), String> {
    let (resolved, values) = resolve(plan, overrides)?;
    if resolved.as_object().is_none_or(|obj| {
        obj.keys()
            .any(|k| !matches!(k.as_str(), "dimensions" | "edits" | "constraints"))
    }) {
        return Err(
            "parametric expects a plan with parameters, dimensions, edits or constraints".into(),
        );
    }
    let model = apply(source, &resolved)?;
    project::validate(&model)?;
    Ok((model, values))
}

struct Resolver<'a> {
    definitions: &'a Map<String, Value>,
    visiting: BTreeSet<String>,
    values: Values,
}

/// Resolve even unused definitions so cycles and invalid inputs never go unnoticed.
/// Only literal parameters may be overridden, preserving derived relationships.
pub fn resolve(spec: &Value, overrides: &Values) -> Result<(Value, Values), String> {
    let mut plan = spec.as_object().ok_or("expected a plan object")?.clone();
    let raw = plan
        .remove("parameters")
        .unwrap_or(Value::Object(Map::new()));
    let definitions = raw.as_object().ok_or("parameters must be an object")?;
    for name in definitions.keys() {
        let mut chars = name.chars();
        if name.len() > 128
            || !chars
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            || !chars.all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
        {
            return Err(format!("invalid parameter name {name:?}"));
        }
    }
    for (name, value) in overrides {
        match definitions.get(name) {
            None => return Err(format!("unknown parameter {name:?}")),
            Some(Value::Number(_)) if value.is_finite() => {}
            Some(_) => {
                return Err(format!(
                    "override for {name:?} needs a numeric input and a finite value"
                ))
            }
        }
    }
    let mut r = Resolver {
        definitions,
        visiting: BTreeSet::new(),
        values: overrides.clone(),
    };
    for name in definitions.keys() {
        r.lookup(name, 0)
            .map_err(|e| format!("parameter {name:?}: {e}"))?;
    }
    for (field, value) in &mut plan {
        if field.starts_with('$') {
            return Err(format!("unexpected top-level expression {field:?}"));
        }
        r.expand(value, 0).map_err(|e| format!("{field}: {e}"))?;
    }
    Ok((Value::Object(plan), r.values))
}

impl Resolver<'_> {
    fn lookup(&mut self, name: &str, depth: usize) -> Result<f64, String> {
        if let Some(&v) = self.values.get(name) {
            return Ok(v);
        }
        let def = self
            .definitions
            .get(name)
            .ok_or_else(|| format!("unknown parameter {name:?}"))?;
        if !self.visiting.insert(name.to_owned()) {
            return Err(format!("parameter cycle at {name:?}"));
        }
        let value = self.number(def, depth)?;
        self.visiting.remove(name);
        self.values.insert(name.to_owned(), value);
        Ok(value)
    }

    fn number(&mut self, expr: &Value, depth: usize) -> Result<f64, String> {
        if depth > MAX_DEPTH {
            return Err("parameter expression or dependency chain too deep".into());
        }
        if let Some(v) = expr.as_f64() {
            return Ok(v);
        }
        if let Some(name) = expr.as_str().and_then(|s| s.strip_prefix('$')) {
            return self.lookup(name, depth + 1);
        }
        let object = expr
            .as_object()
            .filter(|o| o.len() == 1)
            .ok_or("expected a number, $parameter or single numeric expression")?;
        let (op, inputs) = object.iter().next().unwrap();
        let inputs = inputs
            .as_array()
            .ok_or_else(|| format!("{op} expects an array"))?;
        let mut args = Vec::with_capacity(inputs.len());
        for input in inputs {
            args.push(self.number(input, depth + 1)?);
        }
        operators::evaluate(op, &args)
    }

    fn expand(&mut self, value: &mut Value, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("plan nesting too deep".into());
        }
        match value {
            Value::String(s) if s.starts_with("$$") => {
                s.remove(0);
            }
            Value::String(s) if s.starts_with('$') => {
                *value = numeric(self.number(value, 0)?);
            }
            Value::Array(array) => {
                for item in array {
                    self.expand(item, depth + 1)?;
                }
            }
            Value::Object(obj) if obj.keys().any(|k| k.starts_with('$')) => {
                *value = numeric(self.number(value, 0)?);
            }
            Value::Object(map) => {
                for child in map.values_mut() {
                    self.expand(child, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

// Preserve compatibility with integer fields such as segments and radial counts.
fn numeric(v: f64) -> Value {
    if v.fract() == 0. && v.abs() < (1u64 << 53) as f64 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}
