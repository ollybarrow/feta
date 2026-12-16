//! Bounded pattern search on an integer lattice anchored to the source.
//! Rebuild values from the original numbers to prevent cumulative drift.
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Values = BTreeMap<String, f64>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Range {
    min: f64,
    max: f64,
    step: f64,
}

struct Axis {
    name: String,
    start: f64,
    range: Range,
    low: i32,
    high: i32,
}

impl Axis {
    fn value(&self, index: i32) -> f64 {
        (self.start + self.range.step * f64::from(index)).clamp(self.range.min, self.range.max)
    }
}

pub(super) struct Trial {
    location: Vec<i32>,
    pub parameters: Values,
    pub parent: Option<usize>,
    pub method: &'static str,
}

#[derive(Clone, Copy)]
pub(super) struct Score {
    pub failures: usize,
    pub penalty: f64,
}

impl Score {
    fn order(&self, rhs: &Self) -> std::cmp::Ordering {
        self.failures
            .cmp(&rhs.failures)
            .then_with(|| self.penalty.total_cmp(&rhs.penalty))
    }
}

pub(super) struct Search {
    axes: Vec<Axis>,
    trials: Vec<(Trial, Score)>,
    seen: BTreeSet<Vec<i32>>,
}

impl Search {
    pub fn new(variables: BTreeMap<String, Range>, inputs: &Value) -> Result<Self, String> {
        if !(1..=12).contains(&variables.len()) {
            return Err("engineer needs 1 to 12 adjustable parameters".into());
        }
        let mut axes = Vec::new();
        for (name, range) in variables {
            let start = inputs[&name]
                .as_f64()
                .ok_or_else(|| format!("variable {name:?} must be a literal CAD input"))?;
            let span = range.max - range.min;
            if !span.is_finite()
                || span <= 0.
                || range.step <= 0.
                || !range.step.is_finite()
                || span / range.step > 1_000_000.
                || !(range.min..=range.max).contains(&start)
                || start + range.step == start
                || start - range.step == start
            {
                return Err(format!("variable {name:?} needs min < max containing its initial value and a positive step (at most 1000000 intervals)"));
            }
            let low = ((range.min - start) / range.step).floor() as i32;
            let high = ((range.max - start) / range.step).ceil() as i32;
            axes.push(Axis {
                name,
                start,
                range,
                low,
                high,
            });
        }
        Ok(Self {
            axes,
            trials: Vec::new(),
            seen: BTreeSet::new(),
        })
    }

    fn candidate(
        &self,
        location: Vec<i32>,
        parent: Option<usize>,
        method: &'static str,
    ) -> Option<Trial> {
        if self.seen.contains(&location) {
            return None;
        }
        let parameters: Values = self
            .axes
            .iter()
            .zip(&location)
            .map(|(axis, &i)| (axis.name.clone(), axis.value(i)))
            .collect();
        // Endpoints can round to the preceding grid value.
        if self.trials.iter().any(|(t, _)| t.parameters == parameters) {
            return None;
        }
        Some(Trial {
            location,
            parameters,
            parent,
            method,
        })
    }

    pub fn record(&mut self, trial: Trial, score: Score) {
        self.seen.insert(trial.location.clone());
        self.trials.push((trial, score));
    }

    pub fn next(&self) -> Option<Trial> {
        if self.trials.is_empty() {
            return self.candidate(vec![0; self.axes.len()], None, "baseline");
        }
        let mut ranked: Vec<_> = (0..self.trials.len()).collect();
        ranked.sort_by(|&a, &b| self.trials[a].1.order(&self.trials[b].1));
        for i in ranked {
            let (trial, score) = &self.trials[i];
            // Estimate where a steadily decreasing violation reaches zero.
            // This is a proposal only. Every candidate must pass fresh checks.
            if let Some(parent) = trial.parent {
                let (old, before) = &self.trials[parent];
                if score.failures == before.failures && score.penalty < before.penalty {
                    let factor = (score.penalty / (before.penalty - score.penalty))
                        .ceil()
                        .clamp(1., 1_000_000.);
                    let mut projected = trial.location.clone();
                    for ((x, &from), axis) in
                        projected.iter_mut().zip(&old.location).zip(&self.axes)
                    {
                        let delta = (f64::from(*x - from) * factor) as i32;
                        *x = x.saturating_add(delta).clamp(axis.low, axis.high);
                    }
                    if let Some(t) = self.candidate(projected, Some(i), "extrapolate") {
                        return Some(t);
                    }
                }
            }
            for (j, axis) in self.axes.iter().enumerate() {
                for direction in [1, -1] {
                    let mut neighbor = trial.location.clone();
                    neighbor[j] += direction;
                    if (axis.low..=axis.high).contains(&neighbor[j]) {
                        if let Some(t) = self.candidate(neighbor, Some(i), "neighbor") {
                            return Some(t);
                        }
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn search() -> Search {
        Search::new(
            serde_json::from_value(json!({"x":{"min":1,"max":9,"step":2}})).unwrap(),
            &json!({"x":2}),
        )
        .unwrap()
    }

    #[test]
    fn improving_residual_predicts_a_larger_step() {
        let mut s = search();
        for (v, penalty) in [(2., 0.75), (4., 0.5)] {
            let t = s.next().unwrap();
            assert_eq!(t.parameters["x"], v);
            s.record(
                t,
                Score {
                    failures: 1,
                    penalty,
                },
            );
        }
        let projected = s.next().unwrap();
        assert_eq!(projected.method, "extrapolate");
        assert_eq!(projected.parameters["x"], 8.);
    }

    #[test]
    fn visits_both_bounds_once_on_plateaus() {
        let mut s = search();
        let mut values = Vec::new();
        while let Some(t) = s.next() {
            values.push(t.parameters["x"]);
            s.record(
                t,
                Score {
                    failures: 1,
                    penalty: 1.,
                },
            );
        }
        assert_eq!(values, [2., 4., 1., 6., 8., 9.]);
    }
}
