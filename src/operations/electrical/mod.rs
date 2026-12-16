//! Read-only first-order circuit calculations. Inputs are explicit so agents can
//! use these checks before a board, harness or component exists in the scene.
use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};
use std::f64::consts::{PI, TAU};

struct Spec {
    descriptor: fn() -> Value,
    name: &'static str,
    calculate: fn(&Value) -> Result<Value, Fault>,
}

// Keep the executable example and the input bounds beside the equation.
// The very same ranges drive both JSON Schema and runtime validation.
macro_rules! circuit {
    ($name:ident, $description:literal, {
        $($field:ident: $bounds:expr => $example:tt),+ $(,)?
    }, $body:block) => {
        Spec {
            name: concat!("electrical_", stringify!($name)),
            descriptor: || {
                let mut properties = json!({});
                let mut example = json!({});
                $(
                    properties[stringify!($field)] = $bounds.schema();
                    example[stringify!($field)] = json!($example);
                )+
                let mut entry = tool(
                    concat!("electrical_", stringify!($name)),
                    $description, properties, &[$(stringify!($field)),+]
                );
                entry["inputSchema"]["examples"] = json!([example]);
                entry
            },
            calculate: |args| {
                $(let $field = $bounds.read(&args[stringify!($field)], stringify!($field))?;)+
                $body
            },
        }
    };
}

mod networks;
mod power;
mod routing;
mod signals;

fn specs() -> impl Iterator<Item = &'static Spec> {
    networks::TOOLS
        .iter()
        .chain(signals::TOOLS)
        .chain(power::TOOLS)
        .chain(routing::TOOLS)
}

pub(super) fn descriptors() -> Vec<Value> {
    specs().map(|spec| (spec.descriptor)()).collect()
}

pub(super) fn run(_: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let spec = specs()
        .find(|spec| spec.name == op)
        .ok_or("unknown electrical calculator")?;
    (spec.calculate)(&args)
}

#[derive(Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
    integer: bool,
}

const fn range(min: f64, max: f64) -> Range {
    Range {
        min,
        max,
        integer: false,
    }
}

const fn count(min: u32, max: u32) -> Range {
    Range {
        min: min as f64,
        max: max as f64,
        integer: true,
    }
}

impl Range {
    fn schema(self) -> Value {
        let kind = if self.integer { "integer" } else { "number" };
        json!({"type":kind,"minimum":self.min,"maximum":self.max})
    }

    fn read(self, v: &Value, name: &str) -> Result<f64, Fault> {
        if self.integer && !v.is_u64() {
            return Err(format!("{name} must be an integer").into());
        }
        v.as_f64()
            .filter(|x| (self.min..=self.max).contains(x))
            .ok_or_else(|| format!("{name} must be in {}..={}", self.min, self.max).into())
    }
}

struct List(Range, usize);

impl List {
    fn schema(self) -> Value {
        json!({"type":"array","minItems":self.1,"maxItems":128,"items": self.0.schema()})
    }

    fn read(self, v: &Value, name: &str) -> Result<Vec<f64>, Fault> {
        v.as_array()
            .filter(|values| (self.1..=128).contains(&values.len()))
            .ok_or_else(|| format!("{name} needs {} to 128 entries", self.1))?
            .iter()
            .enumerate()
            .map(|(i, value)| self.0.read(value, &format!("{name}[{i}]")))
            .collect()
    }
}

const VOLTS: Range = range(1e-6, 60.);
const LEVEL: Range = range(0., 60.);
const OHMS: Range = range(1e-6, 1e12);
const AMPS: Range = range(1e-9, 100.);
const HZ: Range = range(1e-3, 1e10);
const UF: Range = range(1e-6, 1e7);
const UH: Range = range(1e-3, 1e7);
const TEMP_C: Range = range(-100., 250.);
const FRACTION: Range = range(0., 1.);
const BITS: Range = count(1, 32);
