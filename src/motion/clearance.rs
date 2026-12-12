use super::targets::Targets;
use super::{plan::select, rig::Rig};

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub struct Surfaces {
    left: BTreeSet<String>,
    right: BTreeSet<String>,
    min: f64,
    probe: f64,
    nearest: Option<Value>,
}
impl Surfaces {
    pub fn new(
        s: &Targets<'_>,
        a: &[String],
        b: &[String],
        min: f64,
        probe: Option<f64>,
    ) -> Result<Self, String> {
        let left = select(s, a)?;
        let right = select(s, b)?;
        let probe = probe.unwrap_or(min);
        if min < 0.
            || probe < min
            || left.is_empty()
            || right.is_empty()
            || !left.is_disjoint(&right)
        {
            return Err(
                "clearance needs two nonempty disjoint selections and probe >= min >= 0".into(),
            );
        }
        Ok(Self {
            left,
            right,
            min,
            probe,
            nearest: None,
        })
    }
    fn report(self) -> Value {
        let pass = self.nearest.as_ref().is_none_or(|n| {
            let d = n["distance"].as_f64().unwrap();
            d > 0. && d >= self.min
        });
        json!({"pass":pass,"kind":"clearance","min":self.min,"probe":self.probe,
               "pairs":self.left.len()*self.right.len(),"nearest":self.nearest})
    }
}
pub fn scan(
    s: &Targets,
    bytes: &[u8],
    rig: &Rig,
    mut tests: BTreeMap<usize, Surfaces>,
    results: &mut [Value],
) -> Result<(), String> {
    if tests.is_empty() {
        return Ok(());
    }
    let mut names = BTreeSet::new();
    let mut pairs = 0;
    for test in tests.values() {
        names.extend(test.left.iter().chain(&test.right).cloned());
        pairs += test.left.len() * test.right.len();
    }
    if pairs * rig.times.len() > 10_000_000 {
        return Err("narrow clearance selections to <=10M sampled pairs".into());
    }
    let meshes = s.colliders(bytes, &names)?;
    for (i, t) in rig.times.iter().enumerate() {
        let posed: BTreeMap<_, _> = meshes
            .iter()
            .map(|(name, m)| {
                let f = rig.frame(rig.owners.get(name).copied(), i);
                (name, m.posed(|p| f.point(p)))
            })
            .collect();
        for test in tests.values_mut() {
            if test.nearest.as_ref().is_some_and(|n| n["distance"] == 0.0) {
                continue;
            }
            let mut limit = test
                .nearest
                .as_ref()
                .map_or(test.probe, |v| v["distance"].as_f64().unwrap());
            'pairs: for a in &test.left {
                for b in &test.right {
                    if let Some(hit) = posed[a].closest(&posed[b], limit) {
                        if test.nearest.is_none() || hit.distance < limit {
                            limit = hit.distance;
                            test.nearest = Some(
                                json!({"time":t,"a":a,"b":b,"distance":limit,"points":[hit.a,hit.b]}),
                            );
                        }
                        if limit == 0. {
                            break 'pairs;
                        }
                    }
                }
            }
        }
    }
    for (i, test) in tests {
        results[i] = test.report();
    }
    Ok(())
}
