use super::{Axis, Check, Metric, Plan, Target};
use crate::inspect::PartBounds;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

#[derive(Serialize)]
pub struct Report {
    pub pass: bool,
    pub issues: Vec<String>,
    pub results: Vec<Reading>,
    pub supports: BTreeSet<String>,
}

#[derive(Serialize)]
pub struct Reading {
    label: String,
    parts: String,
    matched: usize,
    metric: Metric,
    axis: Option<Axis>,
    actual: Vec<f64>,
    target: Vec<f64>,
    tolerance: f64,
    pass: bool,
    // Per-part measurements in the same order as actual, including duplicate values.
    names: Vec<String>,
}

impl Plan {
    /// Measure already computed part bounds, e.g. an in-progress assembly.
    pub fn evaluate(&self, parts: &[PartBounds]) -> Report {
        let mut supports = BTreeSet::new();
        let mut issues = vec![];
        let mut results = vec![];
        for check in &self.checks {
            let selected: Vec<_> = parts.iter().filter(|p| check.matches(&p.name)).collect();
            if check.floor_contact() {
                supports.extend(selected.iter().map(|part| part.name.clone()));
            }
            let reading = check.measure(&selected);
            if !reading.pass {
                issues.push(reading.failure());
            }
            results.push(reading);
        }
        // Separate axis lists can have the correct distributions with a missing
        // corner and two feet occupying exactly the same physical location.
        let mut occupied = HashMap::new();
        for part in parts.iter().filter(|p| supports.contains(&p.name)) {
            let key =
                [part.min, part.max].map(|v| v.map(|x| if x == 0. { 0 } else { x.to_bits() }));
            if let Some(other) = occupied.insert(key, &part.name) {
                issues.push(format!(
                    "Ground supports {other:?} and {:?} have identical bounds. Separate repeated parts and check the complete footprint.",
                    part.name
                ));
            }
        }
        Report {
            pass: issues.is_empty(),
            issues,
            results,
            supports,
        }
    }
}

impl Check {
    fn floor_contact(&self) -> bool {
        self.parts != "*"
            && self.metric == Metric::Min
            && self.axis == Some(Axis::Y)
            && match &self.target {
                Target::One(t) => t.abs() <= self.tolerance,
                Target::Each(values) => values.iter().all(|v| v.abs() <= self.tolerance),
            }
    }

    fn measure(&self, parts: &[&PartBounds]) -> Reading {
        let i = self.axis.unwrap_or(Axis::X) as usize;
        let bounds = |p: &PartBounds| (f64::from(p.min[i]), f64::from(p.max[i]));
        let mut values = Vec::new();
        let mut names = Vec::new();
        match self.metric {
            Metric::Count => values.push(parts.len() as f64),
            _ if parts.is_empty() => (),
            metric if self.parts == "*" || matches!(metric, Metric::Span | Metric::CenterSpan) => {
                let mut lo = f64::INFINITY;
                let mut hi = f64::NEG_INFINITY;
                for p in parts {
                    let (a, b) = bounds(p);
                    let c = (a + b) * 0.5;
                    let (a, b) = if metric == Metric::CenterSpan {
                        (c, c)
                    } else {
                        (a, b)
                    };
                    lo = lo.min(a);
                    hi = hi.max(b);
                }
                values.push(match metric {
                    Metric::Min => lo,
                    Metric::Max => hi,
                    Metric::Center => (lo + hi) * 0.5,
                    _ => hi - lo,
                });
            }
            _ => {
                let mut ordered: Vec<_> = parts
                    .iter()
                    .map(|p| {
                        let (a, b) = bounds(p);
                        let val = match self.metric {
                            Metric::Min => a,
                            Metric::Max => b,
                            Metric::Center => (a + b) * 0.5,
                            Metric::Size => b - a,
                            _ => unreachable!(),
                        };
                        (val, p.name.clone())
                    })
                    .collect();
                ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
                (values, names) = ordered.into_iter().unzip();
            }
        }
        let target = match &self.target {
            Target::One(t) => vec![*t; values.len().max(1)],
            Target::Each(ts) => ts.clone(),
        };
        let pass = values.len() == target.len()
            && values
                .iter()
                .zip(&target)
                .all(|(a, t)| (a - t).abs() <= self.tolerance);
        Reading {
            label: self.label.clone(),
            parts: self.parts.clone(),
            matched: parts.len(),
            metric: self.metric,
            axis: self.axis,
            actual: values,
            target,
            tolerance: self.tolerance,
            pass,
            names,
        }
    }
}

impl Reading {
    fn failure(&self) -> String {
        let label = format!("GLB measurement {:?} on {:?}", self.label, self.parts);
        if self.matched == 0 {
            return format!(
                "{label}: no matching geometry. Model the missing parts with the required names."
            );
        }
        if self.actual.len() != self.target.len() {
            return format!(
                "{label}: {} parts, expected {}. Correct the number and naming of physical parts.",
                self.matched,
                self.target.len()
            );
        }
        if self.metric == Metric::Count {
            return format!(
                "{label}: found {} parts, expected {}.",
                self.matched, self.target[0]
            );
        }
        let (k, _) = self
            .actual
            .iter()
            .zip(&self.target)
            .enumerate()
            .map(|(k, (a, t))| (k, (a - t).abs()))
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap();
        let part = self
            .names
            .get(k)
            .map(|s| format!(" for {s}"))
            .unwrap_or_default();
        format!("{label}: {:?} along {:?}{part} measured {:.6} m, expected {:.6} m ± {:.6} m (error {:+.6} m). Fix the geometry and refit its attachments.",
            self.metric, self.axis.unwrap(), self.actual[k], self.target[k], self.tolerance, self.actual[k]-self.target[k])
    }
}
