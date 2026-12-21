use super::{
    pose::{normalize, Pose},
    Plan, V,
};
use crate::motion::transform::{ID, Q};
use crate::motion::{plan::Ease, timeline};
use serde::Deserialize;
use serde_json::Value;
use std::array::from_fn;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub plan: Value,
    pub part: String,
    pub point: V,
    pub controls: Vec<String>,
    pub targets: Vec<[f64; 4]>,
    #[serde(default, deserialize_with = "present")]
    pub orientations: Option<Vec<Q>>,
    #[serde(default, rename = "angleTolerance", deserialize_with = "present")]
    pub angle_tolerance: Option<f64>,
    #[serde(default)]
    pub ease: Ease,
    #[serde(default)]
    pub refine: bool,
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
}

// Omission is allowed. Explicit null would silently discard a constraint.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn default_tolerance() -> f64 {
    0.001
}

impl Request {
    pub fn validate(&mut self, plan: &Plan) -> Result<(), String> {
        let path = &self.targets;
        if !((1..=16).contains(&self.controls.len())
            && self.tolerance > 0.
            && self.tolerance <= 1e9)
        {
            return Err("expected 1..16 controls and a positive tolerance up to 1e9 metres".into());
        }
        if !(2..=1024).contains(&path.len())
            || path[0][0] != 0.
            || path.last().unwrap()[0] != plan.duration
            || path.windows(2).any(|w| w[0][0] >= w[1][0])
        {
            return Err(
                "use 2..1024 increasing [seconds,x,y,z] targets from zero to duration".into(),
            );
        }
        if let Some(rotations) = &mut self.orientations {
            if rotations.len() != path.len() {
                return Err("provide one [x,y,z,w] orientation for each target".into());
            }
            let tolerance = self.angle_tolerance.get_or_insert(0.5);
            if !(*tolerance > 0. && *tolerance <= 180.) {
                return Err("angleTolerance must be positive and at most 180 degrees".into());
            }
            for rotation in rotations {
                *rotation =
                    normalize(*rotation).ok_or("expected a nonzero orientation quaternion")?;
            }
        } else if self.angle_tolerance.is_some() {
            return Err("angleTolerance requires orientations".into());
        }
        if self
            .point
            .iter()
            .chain(path.iter().flatten())
            .any(|x| x.abs() > 1e9)
        {
            return Err("coordinates must be within 1e9 metres of the origin".into());
        }
        Ok(())
    }

    pub fn times(&mut self, plan: &Plan) -> Result<Vec<f64>, String> {
        self.validate(plan)?;
        let path = &self.targets;
        // Rebuild from authored times so a target can supersede a coincident
        // video frame. Distinct authored times still need distinct glTF ticks.
        let keys = plan
            .joints
            .iter()
            .flat_map(|j| j.keys.iter().map(|k| k[0]))
            .chain(path.iter().map(|k| k[0]))
            .collect();
        let times = timeline::samples(keys, plan.fps, plan.duration)?;
        if times.len() > 4096
            || times.len() * plan.joints.len() > 200_000
            || times.len() * self.controls.len() > 40_000
        {
            return Err("IK sample budget exceeded, reduce fps, duration or joint count".into());
        }
        Ok(times)
    }

    pub fn target(&self, t: f64) -> Pose {
        let i = self
            .targets
            .partition_point(|k| k[0] < t)
            .clamp(1, self.targets.len() - 1);
        let [a, b] = [self.targets[i - 1], self.targets[i]];
        let u = ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.);
        let w = if self.ease == Ease::Smooth {
            u * u * (3. - 2. * u)
        } else {
            u
        };
        Pose {
            point: from_fn(|k| a[k + 1] * (1. - w) + b[k + 1] * w),
            rotation: self
                .orientations
                .as_ref()
                .map_or(ID, |q| crate::animation::slerp(q[i - 1], q[i], w)),
        }
    }
}
