//! PCB connectivity follows physical contact on a shared copper layer.
//! Net names alone never establish a connection.
mod contacts;
mod features;
mod geometry;
#[cfg(test)]
mod tests;

use contacts::{connectivity, contacts};
use features::features;
use geometry::{Frame, Shape};
use serde_json::{json, Value};

const EPS: f64 = 1e-7;
const MAX_WARNINGS: usize = 128;

#[derive(Default)]
struct Findings {
    count: usize,
    messages: Vec<String>,
}

impl Findings {
    fn warn(&mut self, message: impl FnOnce() -> String) {
        self.count += 1;
        if self.count <= MAX_WARNINGS {
            self.messages.push(message());
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Body,
    Hole,
    Drill,
    Pad,
    Track,
}

struct Feature<'a> {
    label: String,
    kind: Kind,
    net: &'a str,
    layers: u8,
    shape: Shape,
    bounds: [[f64; 2]; 2],
}

impl<'a> Feature<'a> {
    fn new(label: String, kind: Kind, net: &'a str, layers: u8, shape: Shape) -> Self {
        Self {
            label,
            kind,
            net,
            layers,
            shape,
            bounds: shape.bounds(),
        }
    }

    fn edge(&self, [width, height]: [f64; 2]) -> f64 {
        let [[x, y], [right, bottom]] = self.bounds;
        x.min(y).min(width - right).min(height - bottom)
    }

    fn copper(&self) -> bool {
        matches!(self.kind, Kind::Pad | Kind::Track)
    }
}

fn pair(v: &Value) -> Result<[f64; 2], String> {
    Ok([number(&v[0])?, number(&v[1])?])
}
fn number(v: &Value) -> Result<f64, String> {
    v.as_f64()
        .ok_or_else(|| "expected a numeric PCB dimension".to_owned())
}

/// Input is a normalized board with explicit layer names and dimensions.
pub(super) fn check(plan: &Value) -> Result<Value, String> {
    let mut issues = Findings::default();
    let size = pair(&plan["size_mm"])?;
    let clearance = number(&plan["clearance_mm"])?;
    let edge = number(&plan["edge_clearance_mm"])?;
    let items = features(plan, &mut issues)?;
    for item in &items {
        if item.kind == Kind::Drill {
            continue;
        }
        let gap = item.edge(size);
        let minimum = if item.kind == Kind::Body { 0. } else { edge };
        if gap + EPS < minimum {
            issues.warn(|| {
                format!(
                    "{} has {gap:.4} mm board edge clearance, below {minimum} mm.",
                    item.label
                )
            });
        }
    }
    let sets = contacts(&items, clearance, &mut issues)?;
    let nets = connectivity(&items, sets, &mut issues);
    if issues.count > MAX_WARNINGS {
        issues.messages.push(format!(
            "{} additional PCB warnings omitted.",
            issues.count - MAX_WARNINGS
        ));
    }
    Ok(
        json!({"pass":issues.count==0,"warnings":issues.messages,"violation_count":issues.count,
        "nets":nets,"clearance_mm":clearance,"edge_clearance_mm":edge}),
    )
}
