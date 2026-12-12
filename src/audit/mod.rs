//! Measurements are specified independently of the draft, then evaluated on each GLB.
mod evaluate;
#[cfg(test)]
mod tests;
mod validation;

pub use evaluate::Report;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(try_from = "RawPlan")]
pub struct Plan {
    frame: String,
    checks: Vec<Check>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlan {
    frame: String,
    checks: Vec<Check>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Check {
    label: String,
    parts: String,
    metric: Metric,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    axis: Option<Axis>,
    target: Target,
    tolerance: f64,
    basis: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Metric {
    Count,
    Span,
    CenterSpan,
    Size,
    Center,
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
enum Target {
    One(f64),
    Each(Vec<f64>),
}

impl TryFrom<RawPlan> for Plan {
    type Error = String;

    fn try_from(plan: RawPlan) -> Result<Self, Self::Error> {
        if plan.frame.trim().is_empty() || !(1..=128).contains(&plan.checks.len()) {
            return Err("provide a frame and 1 to 128 measurement checks".into());
        }
        let mut labels = HashSet::new();
        for check in &plan.checks {
            if !labels.insert(check.label.trim().to_lowercase()) {
                return Err(format!("duplicate measurement label {:?}", check.label));
            }
            check
                .validate()
                .map_err(|e| format!("check {:?}: {e}", check.label))?;
        }
        Ok(Self {
            frame: plan.frame,
            checks: plan.checks,
        })
    }
}

impl Plan {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 65536 {
            return Err("measurement plan exceeds 64 KiB".into());
        }
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn inspect(&self, model: &Path) -> Result<Report, String> {
        let parts = crate::inspect::part_bounds(model)?;
        Ok(self.evaluate(&parts))
    }
}

impl Check {
    fn validate(&self) -> Result<(), &'static str> {
        if self.label.trim().is_empty() || self.basis.trim().is_empty() {
            return Err("supply a label and evidence or assumption in basis");
        }
        if self.parts.trim().is_empty()
            || self.parts.trim() != self.parts
            || self.parts.trim_matches('*').contains('*')
            || self.parts.contains("**")
        {
            return Err("use an exact part name or wildcards at its ends");
        }
        if !self.tolerance.is_finite() || self.tolerance < 0. {
            return Err("tolerance must be finite and nonnegative");
        }
        if self.metric == Metric::Count {
            return match self.target {
                Target::One(x) if x >= 1. && x.fract() == 0. && self.tolerance == 0. => Ok(()),
                _ => Err("count needs a positive integer and zero tolerance"),
            };
        }
        if self.axis.is_none() {
            return Err("a length or position requires axis x, y or z");
        }
        let values = match &self.target {
            Target::One(x) => std::slice::from_ref(x),
            Target::Each(_)
                if self.parts == "*"
                    || matches!(self.metric, Metric::Span | Metric::CenterSpan) =>
            {
                return Err("whole-object checks (*), span and center_span take one value")
            }
            Target::Each(v) if (1..=512).contains(&v.len()) && v.is_sorted() => v,
            _ => return Err("use a scalar or 1 to 512 ascending targets"),
        };
        for &x in values {
            if !x.is_finite()
                || matches!(self.metric, Metric::Span | Metric::Size) && x <= self.tolerance
                || self.metric == Metric::CenterSpan && (x < 0. || x > 0. && self.tolerance >= x)
            {
                return Err("use finite targets and meaningful dimensions exceeding tolerance");
            }
        }
        Ok(())
    }

    fn matches(&self, name: &str) -> bool {
        let key = self.parts.trim_matches('*');
        match (self.parts.starts_with('*'), self.parts.ends_with('*')) {
            (true, true) => name.contains(key),
            (true, false) => name.ends_with(key),
            (false, true) => name.starts_with(key),
            (false, false) => name == key,
        }
    }
}
