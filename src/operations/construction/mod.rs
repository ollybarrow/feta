//! Value-only geometric constructions. All lengths use the caller's unit.
use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};

type Answer = Result<Value, Fault>;
const EPS: f64 = 1e-9;
const LIMIT: f64 = 1e9;
const MAX_POINTS: usize = 1024;

struct Point<const N: usize>;
const XY: Point<2> = Point;
const XYZ: Point<3> = Point;

impl<const N: usize> Point<N> {
    fn schema(&self) -> Value {
        json!({"type":"array", "items":SCALAR.schema(), "minItems":N, "maxItems":N})
    }

    fn read(&self, value: &Value, key: &str) -> Result<[f64; N], Fault> {
        let items = value
            .as_array()
            .filter(|a| a.len() == N)
            .ok_or_else(|| format!("{key} requires a {N}-component point or vector"))?;
        let mut p = [0.; N];
        for (x, item) in p.iter_mut().zip(items) {
            *x = SCALAR.read(item, key)?;
        }
        Ok(p)
    }
}

struct Points<const N: usize>(usize, usize);
impl<const N: usize> Points<N> {
    fn schema(&self) -> Value {
        json!({"type":"array", "items":Point::<N>.schema(), "minItems":self.0, "maxItems":self.1})
    }

    fn read(&self, value: &Value, key: &str) -> Result<Vec<[f64; N]>, Fault> {
        let items = value
            .as_array()
            .filter(|a| (self.0..=self.1).contains(&a.len()))
            .ok_or_else(|| format!("{key} requires {} to {} points", self.0, self.1))?;
        items.iter().map(|p| Point::<N>.read(p, key)).collect()
    }
}

struct Number {
    positive: bool,
}
const SCALAR: Number = Number { positive: false };
const LENGTH: Number = Number { positive: true };
impl Number {
    fn schema(&self) -> Value {
        if self.positive {
            json!({"type":"number","exclusiveMinimum":EPS,"maximum":LIMIT})
        } else {
            json!({"type":"number","minimum":-LIMIT,"maximum":LIMIT})
        }
    }
    fn read(&self, value: &Value, key: &str) -> Result<f64, Fault> {
        let x = value
            .as_f64()
            .filter(|v| v.abs() <= LIMIT)
            .ok_or_else(|| format!("{key} expects numbers between -{LIMIT} and {LIMIT}"))?;
        if self.positive && x <= EPS {
            return Err(format!("{key} must exceed {EPS}").into());
        }
        Ok(x)
    }
}

struct Segments;
impl Segments {
    fn schema(&self) -> Value {
        json!({"type":"integer","minimum":1,"maximum":MAX_POINTS-1})
    }
    fn read(&self, value: &Value, key: &str) -> Result<usize, Fault> {
        let n = value
            .as_u64()
            .filter(|&v| v > 0 && v < MAX_POINTS as u64)
            .ok_or_else(|| format!("{key} must be an integer between 1 and {}", MAX_POINTS - 1))?;
        Ok(n as usize)
    }
}

struct Construction {
    name: &'static str,
    describe: fn() -> Value,
    apply: fn(&Value) -> Answer,
}

// Keep examples, input schemas and runtime validation together. Each function
// receives validated arguments in declaration order.
macro_rules! geom {
    ($func:ident, $description:literal, $($key:literal : $kind:expr => $example:tt),+ $(,)?) => {
        Construction {
            name:concat!("geom_",stringify!($func)),
            describe:|| {
                let mut descriptor = tool(concat!("geom_",stringify!($func)), $description,
                    json!({$($key:$kind.schema()),+}), &[$($key),+]);
                descriptor["inputSchema"]["examples"]=json!([{$($key:$example),+}]);
                descriptor
            },
            apply:|args| $func($($kind.read(&args[$key],$key)?),+),
        }
    }
}

mod curves;
mod fillet;
pub(super) use fillet::Fillet;
mod planar;
mod polygons;
mod space;
mod vector2;

fn all() -> impl Iterator<Item = &'static Construction> {
    planar::TOOLS
        .iter()
        .chain(polygons::TOOLS)
        .chain(space::TOOLS)
        .chain(curves::TOOLS)
}

pub(super) fn descriptors() -> Vec<Value> {
    all().map(|item| (item.describe)()).collect()
}

pub(super) fn run(_: &Session, op: &str, args: Value) -> Answer {
    let item = all()
        .find(|item| item.name == op)
        .ok_or("unknown geometric construction")?;
    (item.apply)(&args)
}
