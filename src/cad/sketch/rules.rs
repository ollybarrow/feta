//! Compile named geometric relations once. The numerical solver evaluates
//! signed scalar residuals and their derivatives in the same order.
mod equations;
mod parse;

use serde::Deserialize;
use serde_json::{json, Value};

type Point = [f64; 2];

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Relation {
    Fix { at_mm: Point },
    Horizontal {},
    Vertical {},
    Coincident {},
    Distance { value_mm: f64 },
    DeltaU { value_mm: f64 },
    DeltaV { value_mm: f64 },
    Midpoint {},
    OnLine {},
    PointLineDistance { value_mm: f64 },
    Parallel {},
    Perpendicular {},
    EqualLength {},
    Angle { value_deg: f64 },
}

impl Relation {
    fn arity(self) -> usize {
        match self {
            Self::Fix { .. } => 1,
            Self::Midpoint {} | Self::OnLine {} | Self::PointLineDistance { .. } => 3,
            Self::Parallel {}
            | Self::Perpendicular {}
            | Self::EqualLength {}
            | Self::Angle { .. } => 4,
            _ => 2,
        }
    }

    fn equations(self) -> usize {
        match self {
            Self::Fix { .. } | Self::Midpoint {} | Self::Coincident {} => 2,
            _ => 1,
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Parallel {} | Self::Perpendicular {} | Self::Angle { .. } => "rad",
            _ => "mm",
        }
    }
}

struct Rule {
    label: String,
    kind: String,
    relation: Relation,
    offsets: [usize; 4],
}

pub(super) struct Rules {
    rules: Vec<Rule>,
    coordinates: usize,
}

impl Rules {
    fn check_coordinates(&self, x: &[f64]) -> Result<(), String> {
        if x.len() != self.coordinates || x.iter().any(|v| !v.is_finite()) {
            return Err("invalid sketch coordinates".into());
        }
        Ok(())
    }

    pub fn jacobian(&self, x: &[f64]) -> Result<Vec<Vec<f64>>, String> {
        self.check_coordinates(x)?;
        let mut rows = Vec::with_capacity(self.rules.len() * 2);
        for rule in &self.rules {
            let start = rows.len();
            rule.jacobian(x, &mut rows)
                .map_err(|e| format!("sketch constraint {:?}: {e}", rule.label))?;
            if rows[start..].iter().flatten().any(|v| !v.is_finite()) {
                return Err(format!(
                    "non-finite derivative for sketch constraint {:?}",
                    rule.label
                ));
            }
        }
        Ok(rows)
    }

    pub fn evaluate(&self, x: &[f64]) -> Result<Vec<f64>, String> {
        self.check_coordinates(x)?;
        let mut out = Vec::with_capacity(self.rules.len() * 2);
        for rule in &self.rules {
            rule.evaluate(x, &mut out)
                .map_err(|e| format!("sketch constraint {:?}: {e}", rule.label))?;
        }
        Ok(out)
    }

    pub fn report(&self, residuals: &[f64]) -> Value {
        let mut residuals = residuals.iter();
        Value::Array(self.rules.iter().map(|rule| {
            let error = residuals.by_ref().take(rule.relation.equations())
                .fold(0_f64, |max, r| max.max(r.abs()));
            json!({"label":rule.label, "type":rule.kind, "unit":rule.relation.unit(), "residual":error})
        }).collect())
    }
}

#[cfg(test)]
mod tests;
