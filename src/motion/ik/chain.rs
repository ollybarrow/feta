//! Collapse each chain of drives to one keyed input, including limits on followers.
use super::pose::{Pose, Twist};
use super::{Joint, Kind, Plan, Request, Rig, V};
use crate::animation::Key;
use crate::motion::transform::{cross, product, scale, spin, sub, unit, Frame, ID};

#[derive(Clone, Copy)]
struct Input<'a> {
    root: &'a Joint,
    control: Option<usize>,
    ratio: f64,
    offset: f64,
}

struct Segment<'a> {
    input: Input<'a>,
    pivot: V,
    axis: V,
    hinge: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Bound {
    pub low: f64,
    pub high: f64,
    pub step: f64,
    delta: f64,
}

pub(super) struct Chain<'a> {
    segments: Vec<Segment<'a>>,
    point: V,
    pub bounds: Vec<Bound>,
    pub seed: Vec<f64>,
}

impl<'a> Chain<'a> {
    pub fn new(r: &Request, plan: &'a Plan, rig: &Rig) -> Result<Self, String> {
        let owner = *rig.owners.get(&r.part).ok_or("part needs a joint")?;
        let (joints, _) = plan.prepare()?;
        let mut bounds = Vec::new();
        let mut seed = Vec::new();
        for (k, id) in r.controls.iter().enumerate() {
            let &i = rig
                .index
                .get(id)
                .ok_or_else(|| format!("unknown control {id}"))?;
            let joint = joints[i];
            if joint.drive.is_some() || r.controls[..k].contains(id) {
                return Err(format!("control {id} must be unique and keyed directly"));
            }
            let [low, high] = joint
                .limits
                .ok_or_else(|| format!("control {id} needs limits"))?;
            let step = if joint.kind == Kind::Hinge {
                1f64.to_degrees()
            } else {
                1.
            };
            bounds.push(Bound {
                low,
                high,
                step,
                delta: f64::INFINITY,
            });
            seed.push(joint.sample(0.));
        }

        let mut inputs: Vec<Input> = Vec::new();
        for &joint in &joints {
            let mut input = Input {
                root: joint,
                control: r.controls.iter().position(|id| id == &joint.id),
                ratio: 1.,
                offset: 0.,
            };
            if let Some(d) = &joint.drive {
                input = inputs[rig.index[&d.joint]];
                input.ratio *= d.ratio;
                input.offset = input.offset * d.ratio + d.offset;
            }
            if !input.ratio.is_finite() || !input.offset.is_finite() {
                return Err("drive coefficients exceed solver range".into());
            }
            if let Some(k) = input.control.filter(|_| input.ratio != 0.) {
                let b = &mut bounds[k];
                let limits = joint.limits.unwrap_or([-1e9, 1e9]);
                let [a, c] = limits.map(|v| (v.clamp(-1e9, 1e9) - input.offset) / input.ratio);
                b.low = b.low.max(a.min(c));
                b.high = b.high.min(a.max(c));
                if joint.kind == Kind::Hinge {
                    b.delta = b.delta.min(179.998 / input.ratio.abs());
                }
            }
            inputs.push(input);
        }
        let mut segments = vec![];
        let mut index = Some(owner);
        while let Some(i) = index {
            let j = joints[i];
            segments.push(Segment {
                input: inputs[i],
                axis: j.axis.and_then(unit).ok_or("invalid joint axis")?,
                pivot: j.pivot.unwrap_or_default(),
                hinge: j.kind == Kind::Hinge,
            });
            index = rig.states[i].track.parent;
        }
        segments.reverse();
        for (k, b) in bounds.iter_mut().enumerate() {
            if b.low >= b.high
                || !segments
                    .iter()
                    .any(|s| s.input.control == Some(k) && s.input.ratio != 0.)
            {
                return Err(format!(
                    "control {} has no travel or does not drive {}",
                    r.controls[k], r.part
                ));
            }
            b.step = b.step.min(b.high - b.low);
            seed[k] = seed[k].clamp(b.low, b.high);
        }
        Ok(Self {
            segments,
            point: r.point,
            bounds,
            seed,
        })
    }

    pub fn limits(&self, prior: Option<&[f64]>) -> Vec<Bound> {
        let mut bounds = self.bounds.clone();
        if let Some(q) = prior {
            for (b, &x) in bounds.iter_mut().zip(q) {
                b.low = b.low.max(x - b.delta);
                b.high = b.high.min(x + b.delta);
            }
        }
        bounds
    }

    /// Sum world-space joint velocities for all joints sharing a control.
    pub fn evaluate(&self, time: f64, q: &[f64], weight: f64) -> (Pose, Vec<Twist>) {
        let mut rotation = ID;
        let mut base = Frame::REST;
        let mut axes = vec![];
        for s in &self.segments {
            let input = s.input;
            let x = input
                .control
                .map_or_else(|| input.root.sample(time), |i| q[i]);
            let v = x * input.ratio + input.offset;
            if let Some(k) = input.control {
                let gain = if s.hinge {
                    input.ratio.to_radians()
                } else {
                    input.ratio
                };
                axes.push((
                    k,
                    scale(base.vector(s.axis), gain),
                    s.hinge.then(|| base.point(s.pivot)),
                ));
            }
            let key = Key {
                offset: if s.hinge { [0.; 3] } else { scale(s.axis, v) },
                rotation: if s.hinge { spin(s.axis, v) } else { ID },
                scale: [1.; 3],
            };
            if weight != 0. && s.hinge {
                rotation = product(rotation, key.rotation);
            }
            base = base.child(s.pivot, ID, key);
        }
        let actual = base.point(self.point);
        let mut columns = vec![[0.; 6]; q.len()];
        for (k, axis, pivot) in axes {
            let velocity = pivot.map_or(axis, |p| cross(axis, sub(actual, p)));
            let step = self.bounds[k].step;
            for i in 0..3 {
                columns[k][i] += velocity[i] * step;
                if pivot.is_some() {
                    columns[k][i + 3] += axis[i] * step * weight;
                }
            }
        }
        (
            Pose {
                point: actual,
                rotation,
            },
            columns,
        )
    }
}
