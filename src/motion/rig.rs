use super::targets::Targets;
use super::{
    plan::{select, Joint, Kind, Plan},
    transform::*,
};
use crate::animation::{Key, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct State {
    pub track: Track,
    pub frames: Vec<Frame>,
    pub values: Vec<f64>,
    pub limits: Option<[f64; 2]>,
}
pub struct Rig {
    pub times: Vec<f64>,
    pub states: Vec<State>,
    pub owners: BTreeMap<String, usize>,
    pub index: BTreeMap<String, usize>,
}
impl Rig {
    pub fn build(s: &Targets<'_>, plan: &Plan) -> Result<Self, String> {
        let (ordered, times) = plan.prepare()?;
        let mut rig = Self {
            times,
            states: vec![],
            owners: BTreeMap::new(),
            index: BTreeMap::new(),
        };
        for j in ordered {
            let state = rig
                .evaluate(s, j)
                .map_err(|e| format!("joint {}: {e}", j.id))?;
            let i = rig.states.len();
            for name in &state.track.nodes {
                if let Some(old) = rig.owners.insert(name.clone(), i) {
                    return Err(format!(
                        "{name} belongs to both {} and {}",
                        rig.states[old].track.name, j.id
                    ));
                }
            }
            rig.index.insert(j.id.clone(), i);
            rig.states.push(state);
        }
        for (i, state) in rig.states.iter().enumerate() {
            if state.track.nodes.is_empty() && !rig.states.iter().any(|x| x.track.parent == Some(i))
            {
                return Err(format!(
                    "joint {} has no parts or children",
                    state.track.name
                ));
            }
        }
        Ok(rig)
    }
    pub fn frame(&self, owner: Option<usize>, i: usize) -> Frame {
        owner.map_or(Frame::REST, |n| self.states[n].frames[i])
    }
    fn evaluate(&self, s: &Targets<'_>, j: &Joint) -> Result<State, String> {
        let mut selected = select(s, &j.parts)?;
        let except = select(s, &j.except)?;
        selected.retain(|name| !except.contains(name));
        if !j.parts.is_empty() && selected.is_empty() {
            return Err("empty after exclusions".into());
        }
        let parent = j.parent.as_ref().map(|name| self.index[name]);
        let to = j.to.as_ref().map(|name| self.index[name]);
        let pivot = j.pivot.unwrap_or_default();
        let rest = sub(j.end.unwrap_or_default(), pivot);
        let axis = if j.kind == Kind::Link {
            unit(rest)
        } else {
            j.axis.and_then(unit)
        }
        .ok_or("invalid axis")?;
        let basis = if j.kind == Kind::Link {
            align(Y, axis)
        } else {
            ID
        };
        let mut track = Track {
            name: j.id.clone(),
            parent,
            nodes: selected.into_iter().collect(),
            pivot,
            basis,
            keys: vec![],
        };
        let mut frames = vec![];
        let mut values: Vec<f64> = vec![];
        for (i, &time) in self.times.iter().enumerate() {
            let base = self.frame(parent, i);
            let mut k = Key {
                rotation: ID,
                offset: [0.; 3],
                scale: [1.; 3],
            };
            let value = if let Some(end) = j.end {
                let delta = sub(base.local(self.frame(to, i).point(end)), pivot);
                let dir = unit(delta).ok_or("link collapsed")?;
                k.rotation = product(align(axis, dir), basis);
                k.scale[1] = len(delta) / len(rest);
                if !(1e-6..=1e6).contains(&k.scale[1]) {
                    return Err("invalid link stretch".into());
                }
                len(delta)
            } else {
                let v = if let Some(d) = &j.drive {
                    self.states[self.index[&d.joint]].values[i] * d.ratio + d.offset
                } else {
                    j.sample(time)
                };
                if j.kind == Kind::Hinge {
                    if values
                        .last()
                        .is_some_and(|last| (v - *last).abs() >= 179.999)
                    {
                        return Err(format!(
                            "rotation reaches 180 degrees per sample at {time}s, increase fps"
                        ));
                    }
                    k.rotation = spin(axis, v);
                } else {
                    k.offset = scale(axis, v);
                }
                v
            };
            if !value.is_finite() || value.abs() > 1e9 {
                return Err("out of range joint value".into());
            }
            frames.push(base.child(pivot, basis, k));
            values.push(value);
            track.keys.push(k);
        }
        Ok(State {
            track,
            frames,
            values,
            limits: j.limits,
        })
    }
    pub fn summary(&self) -> Vec<Value> {
        self.states.iter().map(|s| {
            let lo = s.values.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = s.values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let breach = s.limits.and_then(|[a, b]| {
                s.values.iter().position(|v| *v < a - 1e-10 || *v > b + 1e-10)
            });
            json!({"joint":s.track.name,"parent":s.track.parent.map(|i|&self.states[i].track.name),
                "parts":s.track.nodes.len(),"min":lo,"max":hi,"span":hi-lo,"limits":s.limits,
                "pass":breach.is_none(),"firstFailure":breach.map(|i|json!({"time":self.times[i],"value":s.values[i]}))})
        }).collect()
    }
}
