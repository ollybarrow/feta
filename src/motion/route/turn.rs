//! Orientations at which a rigid payload may translate. Turns between them
//! are continuous, unwrapped hinge movements with a fixed slider offset.
use super::V;
use crate::model::math::unit;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Turn {
    pub pivot: V,
    pub axis: V,
    pub angles: Vec<f64>,
    pub at_waypoints: Option<Vec<f64>>,
}

impl Turn {
    pub fn prepare(&mut self, count: usize) -> Result<(), String> {
        let scale = self.axis.map(f64::abs).into_iter().fold(0., f64::max);
        if scale == 0. || scale > 1e9 || self.pivot.iter().any(|v| v.abs() > 1e9) {
            return Err("expected a nonzero turn axis and coordinates within ±1e9".into());
        }
        self.axis = unit(self.axis.map(|v| v / scale)).ok_or("invalid turn axis")?;
        if !(1..=8).contains(&self.angles.len()) || self.angles.iter().any(|a| a.abs() > 180.) {
            return Err("provide 1..8 extra turn angles within ±180 degrees".into());
        }
        self.angles.push(0.);
        self.angles.sort_by(f64::total_cmp);
        if self.angles.windows(2).any(|w| w[0] == w[1]) {
            return Err("turn angles must be distinct and nonzero (0 is implicit)".into());
        }
        if let Some(goals) = &self.at_waypoints {
            if goals.len() != count || goals.iter().any(|v| !self.angles.contains(v)) {
                return Err(
                    "expected one allowed angle or zero per waypoint in atWaypoints".into(),
                );
            }
        }
        Ok(())
    }

    pub fn goal(&self, index: usize) -> f64 {
        self.at_waypoints.as_ref().map_or(0., |v| v[index])
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub offset: V,
    pub angle: f64,
}

impl Pose {
    pub const START: Self = Self {
        offset: [0.; 3],
        angle: 0.,
    };

    // Preserve direction even for a half-turn at 1 fps. glTF LINEAR
    // interpolates rotations along the shortest quaternion arc.
    pub fn append(self, path: &mut Vec<Self>) {
        let start = path.last().unwrap().angle;
        if (self.angle - start).abs() > 90. {
            path.push(Self {
                offset: self.offset,
                angle: (self.angle + start) * 0.5,
            });
        }
        path.push(self);
    }
}
