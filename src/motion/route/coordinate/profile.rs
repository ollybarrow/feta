//! Synchronized rest-to-rest translation and rotation on one leg.
//! The analytic reference sets the timing. Clearance uses the actual
//! piecewise-linear bake, including every intermediate frame.
use super::Pose;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    acceleration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    angular_speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    angular_acceleration: Option<f64>,
}

#[derive(Serialize)]
pub(super) struct Profile {
    kind: &'static str,
    limits: Limits,
    legs: Vec<Leg>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Leg {
    frames: usize,
    distance: f64,
    degrees: f64,
    peak_speed: f64,
    peak_acceleration: f64,
    peak_angular_speed: f64,
    peak_angular_acceleration: f64,
}

// s, s' and s'' meet the rest boundary conditions at both endpoints.
// s' reaches 15/8 at 1/2. |s''| reaches 10/√3 at (3 ± √3)/6.
pub(super) fn progress(u: f64) -> f64 {
    u * u * u * (10. + u * (6. * u - 15.))
}

impl Profile {
    pub fn new(limits: Limits) -> Self {
        Self {
            kind: "quintic",
            limits,
            legs: Vec::new(),
        }
    }

    pub fn append(
        &mut self,
        from: Pose,
        to: Pose,
        minimum: usize,
        fps: u32,
    ) -> Result<usize, String> {
        let [x, y, z] = crate::motion::transform::sub(to.offset, from.offset);
        let distance = x.hypot(y).hypot(z);
        let degrees = to.angle - from.angle;
        let l = self.limits;
        let pair = |v: Option<f64>, a: Option<f64>, moved: bool, keys: &str| match (v, a) {
            (None, None) if !moved => Ok((0., 0.)),
            (Some(v), Some(a)) if v > 0. && a > 0. => Ok((v, a)),
            _ => Err(format!("set positive {keys} together in limits")),
        };
        let (v, a) = pair(
            l.speed,
            l.acceleration,
            distance > 0.,
            "speed and acceleration",
        )?;
        let (w, b) = pair(
            l.angular_speed,
            l.angular_acceleration,
            degrees != 0.,
            "angularSpeed and angularAcceleration",
        )?;
        let rate = f64::from(fps);
        // Test the rounded duration directly. Never clamp to a shorter move
        // when the time needed for either channel exceeds the frame budget.
        for frames in minimum.max(4)..=240 {
            // Divide last so an exact limit (e.g. 336° in 7 frames)
            // doesn't gain a frame from rounding the duration twice.
            let speed = |d: f64| 1.875 * d * rate / frames as f64;
            let acceleration =
                |d: f64| (10. / 3_f64.sqrt()) * d * rate * rate / (frames * frames) as f64;
            let leg = Leg {
                frames,
                distance,
                degrees,
                peak_speed: speed(distance),
                peak_acceleration: acceleration(distance),
                peak_angular_speed: speed(degrees.abs()),
                peak_angular_acceleration: acceleration(degrees.abs()),
            };
            if leg.peak_speed <= v
                && leg.peak_acceleration <= a
                && leg.peak_angular_speed <= w.min(90. * rate)
                && leg.peak_angular_acceleration <= b
            {
                self.legs.push(leg);
                return Ok(frames);
            }
        }
        Err("limits require more than 240 travel frames, reduce fps or shorten the move".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_signed_turns_without_aliasing_even_when_limits_are_loose() {
        let mut profile = Profile::new(Limits {
            speed: None,
            acceleration: None,
            angular_speed: Some(1e9),
            angular_acceleration: Some(1e9),
        });
        for (angle, fps, expected) in [(-1., 24, 4), (336., 5, 7), (360., 24, 8), (-3600., 24, 75)]
        {
            let to = Pose {
                angle,
                ..Pose::START
            };
            let frames = profile.append(Pose::START, to, 1, fps).unwrap();
            assert_eq!(frames, expected);
            let mut previous = 0.;
            for i in 1..=frames {
                let next = progress(i as f64 / frames as f64);
                assert!(next > previous && (next - previous) * angle.abs() <= 90.);
                previous = next;
            }
            assert_eq!(previous, 1.);
        }
    }
}
