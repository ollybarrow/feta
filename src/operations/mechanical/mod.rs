//! Read-only, closed-form design estimates. Dimensions come from the caller,
//! not from a scene's (potentially rotated) bounding boxes.
use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy)]
enum Range {
    Positive,
    Nonnegative,
    Signed,
    Integer(u64),
    Sweep,
    Acute,
    Poisson,
}
use Range::*;

impl Range {
    fn schema(self) -> Value {
        match self {
            Positive => json!({"type":"number","exclusiveMinimum":0}),
            Nonnegative => json!({"type":"number","minimum":0}),
            Signed => json!({"type":"number"}),
            Integer(min) => json!({"type":"integer","minimum":min,"maximum":1_000_000}),
            Sweep => json!({"type":"number","exclusiveMinimum":0,"maximum":360}),
            Acute => json!({"type":"number","exclusiveMinimum":0,"exclusiveMaximum":90}),
            Poisson => json!({"type":"number","exclusiveMinimum":-1,"exclusiveMaximum":0.5}),
        }
    }

    fn read(self, key: &str, value: &Value) -> Result<f64, Fault> {
        let x = value
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{key} must be a finite number"))?;
        let valid = match self {
            Positive => x > 0.0,
            Nonnegative => x >= 0.0,
            Signed => true,
            Integer(min) => value
                .as_u64()
                .is_some_and(|n| (min..=1_000_000).contains(&n)),
            Sweep => x > 0.0 && x <= 360.0,
            Acute => x > 0.0 && x < 90.0,
            Poisson => x > -1.0 && x < 0.5,
        };
        if !valid {
            return Err(format!("{key} must satisfy {}", self.schema()).into());
        }
        Ok(x)
    }
}

struct Calculation {
    name: &'static str,
    description: &'static str,
    inputs: &'static [(&'static str, Range)],
    example: fn() -> Value,
    solve: fn(&Value) -> Result<Value, Fault>,
}

// A single declaration ties each solver's typed inputs to its public schema
// and runnable example. Keep the mathematical symbols local to the solver.
macro_rules! calculation {
    ($name:literal, $description:literal,
      [$($var:ident: $key:literal $kind:ident $(($min:literal))? = $example:expr),+ $(,)?],
      $body:block $(,)?) => {
        Calculation {
            name: concat!("mech_", $name),
            description: $description,
            inputs: &[$(($key, $kind $(($min))?)),+],
            example: || json!({$($key: $example),+}),
            solve: |args| {
                $(let $var = $kind $(($min))?.read($key, &args[$key])?;)+
                $body
            },
        }
    }
}

mod drives;
mod dynamics;
mod motion;
mod strength;
mod systems;

fn calculations() -> impl Iterator<Item = &'static Calculation> {
    [
        drives::TOOLS,
        motion::TOOLS,
        strength::TOOLS,
        systems::TOOLS,
        dynamics::TOOLS,
    ]
    .into_iter()
    .flatten()
}

pub(super) fn descriptors() -> Vec<Value> {
    calculations()
        .map(|calc| {
            let mut props = json!({});
            let mut keys = Vec::new();
            for &(key, kind) in calc.inputs {
                props[key] = kind.schema();
                keys.push(key);
            }
            let mut descriptor = tool(calc.name, calc.description, props, &keys);
            descriptor["inputSchema"]["examples"] = json!([(calc.example)()]);
            descriptor
        })
        .collect()
}

pub(super) fn run(_: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let calc = calculations()
        .find(|c| c.name == op)
        .ok_or_else(|| format!("unknown mechanical calculation {op}"))?;
    let result = (calc.solve)(&args)?;
    // All results are flat objects. serde_json serializes non-finite f64 as null.
    if result
        .as_object()
        .is_none_or(|v| v.values().any(Value::is_null))
    {
        return Err(
            format!("{op} exceeded the numerical range, check units and dimensions").into(),
        );
    }
    Ok(result)
}
