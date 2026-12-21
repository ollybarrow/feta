//! Rigid tool frames and spatial errors in the axes of the rest model.
use super::{len, sub, Request, Rig, V};
use crate::motion::transform::{product, scale, ID, Q};

pub(super) fn normalize(q: Q) -> Option<Q> {
    // Scale first so an equivalent quaternion with large or tiny components
    // doesn't overflow or underflow while taking its norm.
    let largest = q.iter().map(|x| x.abs()).fold(0., f64::max);
    if largest == 0. || !largest.is_finite() {
        return None;
    }
    let scaled = q.map(|x| x / largest);
    let norm = scaled.iter().map(|x| x * x).sum::<f64>().sqrt();
    Some(scaled.map(|x| x / norm))
}

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub point: V,
    pub rotation: Q,
}

impl Pose {
    // All tracks in a literal IK plan are rigid, with identity rest basis.
    pub fn replay(r: &Request, rig: &Rig, owner: usize, index: usize) -> Self {
        let mut rotation = ID;
        if r.orientations.is_some() {
            let mut joint = Some(owner);
            while let Some(j) = joint {
                let track = &rig.states[j].track;
                rotation = product(track.keys[index].rotation, rotation);
                joint = track.parent;
            }
        }
        Self {
            point: rig.frame(Some(owner), index).point(r.point),
            rotation,
        }
    }

    pub fn residual(self, actual: Self, weight: f64) -> Residual {
        let linear = sub(self.point, actual.point);
        let angular = if weight == 0. {
            [0.; 3]
        } else {
            // Left multiplication applies the correction in world space.
            // q and -q represent the same orientation. Choose the short turn.
            let [x, y, z, w] = actual.rotation;
            let [a, b, c, d] = product(self.rotation, [-x, -y, -z, w]);
            let v = [a, b, c];
            let s = len(v);
            if s == 0. {
                [0.; 3]
            } else {
                scale(v, (2. * s.atan2(d.abs()) / s).copysign(d))
            }
        };
        let [x, y, z] = linear;
        let [a, b, c] = scale(angular, weight);
        let distance = len(linear);
        let angle = len(angular);
        Residual {
            twist: [x, y, z, a, b, c],
            distance,
            degrees: angle.to_degrees(),
            cost: if weight == 0. {
                distance
            } else {
                distance.hypot(weight * angle)
            },
        }
    }
}

pub(super) type Twist = [f64; 6];

#[derive(Clone, Copy)]
pub(super) struct Residual {
    pub twist: Twist,
    pub distance: f64,
    pub degrees: f64,
    pub cost: f64,
}

impl Residual {
    pub fn passes(self, r: &Request) -> bool {
        self.distance <= r.tolerance && self.degrees <= r.angle_tolerance.unwrap_or(0.)
    }
}

impl Request {
    // Metres per radian. Keep both blocks of the damped system well scaled
    // even for extreme tolerance ratios. Acceptance always uses both limits.
    pub fn weight(&self) -> f64 {
        self.angle_tolerance.map_or(0., |degrees| {
            (self.tolerance / degrees.to_radians()).clamp(0.002, 10.)
        })
    }
}
