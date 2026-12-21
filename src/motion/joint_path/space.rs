//! Evaluate a joint configuration in the same topological order as a baked rig.
use super::Pose;
use crate::animation::Key;
use crate::motion::{
    plan::{Joint, Kind, Plan},
    transform::{scale, spin, unit, Frame, ID, V},
    Rig,
};

pub(super) struct Axis {
    pub parent: Option<usize>,
    pub pivot: V,
    pub hinge: bool,
    pub controlled: bool,
    pub direction: V,
    input: Input,
    limits: [f64; 2],
}

enum Input {
    Control(usize),
    Drive(usize, f64, f64),
    Fixed(f64),
}

pub(super) struct Space {
    pub axes: Vec<Axis>,
    pub bounds: Vec<[f64; 2]>,
}

impl Space {
    pub fn new(plan: &Plan, rig: &Rig, controls: &[String]) -> Result<Self, String> {
        let ordered = plan.prepare()?.0;
        let mut bounds = vec![[-1e9_f64, 1e9]; controls.len()];
        for (k, id) in controls.iter().enumerate() {
            let &i = rig
                .index
                .get(id)
                .ok_or_else(|| format!("unknown control {id}"))?;
            let j = ordered[i];
            if controls[..k].contains(id)
                || j.drive.is_some()
                || !matches!(j.limits,Some([a,b]) if a<b)
            {
                return Err(format!(
                    "control {id} must be distinct, keyed and have nonzero limits"
                ));
            }
        }
        let mut axes = Vec::new();
        // Intersect every follower's limits with the root control interval.
        // Evaluation still applies each drive separately to match playback.
        let mut roots: Vec<Option<(usize, f64, f64)>> = vec![];
        for (j, state) in ordered.into_iter().zip(&rig.states) {
            let (input, root) = if let Some(d) = &j.drive {
                let i = rig.index[&d.joint];
                let root = roots[i].map(|(k, m, b)| (k, m * d.ratio, b * d.ratio + d.offset));
                (Input::Drive(i, d.ratio, d.offset), root)
            } else if let Some(k) = controls.iter().position(|id| id == &j.id) {
                (Input::Control(k), Some((k, 1., 0.)))
            } else {
                let value = j.keys[0][1];
                if j.keys.iter().any(|key| key[1] != value) {
                    return Err(format!("include moving joint {} in controls", j.id));
                }
                (Input::Fixed(value), None)
            };
            let limits = j.limits.unwrap_or([-1e9, 1e9]);
            if let Some((k, m, b)) = root {
                if !m.is_finite() || !b.is_finite() {
                    return Err("drive chain exceeds numerical range".into());
                }
                if m != 0. {
                    let [x, y] = limits.map(|v| (v.clamp(-1e9, 1e9) - b) / m);
                    let [a, z] = bounds[k];
                    bounds[k] = [a.max(x.min(y)), z.min(x.max(y))];
                    if bounds[k][0] > bounds[k][1] {
                        return Err("drive limits leave no feasible interval".into());
                    }
                }
            }
            roots.push(root);
            axes.push(Axis {
                input,
                controlled: root.is_some(),
                limits,
                parent: state.track.parent,
                pivot: state.track.pivot,
                hinge: j.kind == Kind::Hinge,
                direction: j.axis.and_then(unit).ok_or("invalid joint axis")?,
            });
        }
        Ok(Self { axes, bounds })
    }

    pub fn values(&self, q: &Pose) -> Result<Vec<f64>, String> {
        let mut values: Vec<f64> = Vec::with_capacity(self.axes.len());
        for axis in &self.axes {
            let x = match axis.input {
                Input::Control(k) => q[k],
                Input::Drive(i, m, b) => values[i] * m + b,
                Input::Fixed(x) => x,
            };
            let [lo, hi] = axis.limits;
            if !x.is_finite() || x.abs() > 1e9 || x < lo - 1e-10 || x > hi + 1e-10 {
                return Err("configuration outside driven limits".into());
            }
            values.push(x);
        }
        Ok(values)
    }

    pub fn frames(&self, values: &[f64]) -> Vec<Frame> {
        let mut frames = Vec::with_capacity(values.len());
        for (j, &x) in self.axes.iter().zip(values) {
            let base = j.parent.map_or(Frame::REST, |i| frames[i]);
            let key = Key {
                scale: [1.; 3],
                rotation: if j.hinge { spin(j.direction, x) } else { ID },
                offset: if j.hinge {
                    [0.; 3]
                } else {
                    scale(j.direction, x)
                },
            };
            frames.push(base.child(j.pivot, ID, key));
        }
        frames
    }

    pub fn common(&self, mut a: Option<usize>, mut b: Option<usize>) -> Option<usize> {
        while a != b {
            if a > b {
                a = self.axes[a?].parent;
            } else {
                b = self.axes[b?].parent;
            }
        }
        a
    }
}

pub(super) fn stops(plan: &Plan, ids: &[String]) -> Result<Vec<(f64, Pose)>, String> {
    let controls: Vec<&Joint> = ids
        .iter()
        .map(|id| plan.joints.iter().find(|j| j.id == *id).unwrap())
        .collect();
    let mut times = vec![0., plan.duration];
    for joint in &controls {
        times.extend(joint.keys.iter().map(|k| k[0]));
    }
    times.sort_by(f64::total_cmp);
    times.dedup();
    if times.len() > 256 {
        return Err("use at most 256 required joint poses".into());
    }
    Ok(times
        .into_iter()
        .map(|t| (t, controls.iter().map(|j| j.sample(t)).collect()))
        .collect())
}
