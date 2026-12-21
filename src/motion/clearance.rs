use super::targets::Targets;
use super::{plan::select, rig::Rig};

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub struct Surfaces {
    pub(super) left: BTreeSet<String>,
    pub(super) right: BTreeSet<String>,
    pub(super) min: f64,
    pub(super) probe: f64,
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
    pub(super) fn pairs(&self) -> usize {
        self.left.len() * self.right.len()
    }
    fn pass(&self) -> bool {
        self.nearest.as_ref().is_none_or(|n| {
            let d = n["distance"].as_f64().unwrap();
            d > 0. && d >= self.min
        })
    }
    fn report(self) -> Value {
        json!({"pass":self.pass(),"kind":"clearance","min":self.min,"probe":self.probe,
               "pairs":self.pairs(),"nearest":self.nearest})
    }
}
pub fn scan(
    s: &Targets,
    bytes: &[u8],
    rig: &Rig,
    mut tests: BTreeMap<usize, Surfaces>,
    results: &mut [Value],
) -> Result<(), String> {
    visit(s, bytes, rig, &mut tests, None)?;
    for (i, test) in tests {
        results[i] = test.report();
    }
    Ok(())
}

// Animation retains the global minimum. Review drains each witness before
// the next pose so the search starts again with the full probe radius.
pub(super) fn visit(
    s: &Targets,
    bytes: &[u8],
    rig: &Rig,
    tests: &mut BTreeMap<usize, Surfaces>,
    mut history: Option<&mut [Vec<Value>]>,
) -> Result<(), String> {
    if tests.is_empty() {
        return Ok(());
    }
    let mut names = BTreeSet::new();
    let mut pairs = 0;
    for test in tests.values() {
        names.extend(test.left.iter().chain(&test.right).cloned());
        pairs += test.pairs();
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
        for (&index, test) in tests.iter_mut() {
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
            if let Some(ref mut tracks) = history {
                let pass = test.pass();
                let mut sample = test.nearest.take().unwrap_or(Value::Null);
                if let Some(o) = sample.as_object_mut() {
                    o.remove("time");
                    o.insert("pass".into(), json!(pass));
                }
                tracks[index].push(sample);
            }
        }
    }
    Ok(())
}
