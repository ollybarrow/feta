//! Sample each prescribed leg on the travel clock, before scheduling waits.
use super::{BTreeSet, Path, Payload, Pose, Profile, Waypoint};
use crate::motion::route::coordinate::profile::progress;

impl Waypoint {
    fn sample(
        &self,
        points: &mut Vec<Pose>,
        profile: &mut Option<Profile>,
        rotating: bool,
        fps: u32,
    ) -> Result<(), String> {
        let from = *points.last().unwrap();
        let to = Pose {
            angle: self.angle.unwrap_or(0.),
            offset: self.offset,
        };
        if rotating != self.angle.is_some() || to.angle.abs() > 3600. {
            return Err("set angle exactly when turn is set, within ±3600°".into());
        }
        if (to.offset == from.offset && to.angle == from.angle)
            || to.offset.iter().any(|v| v.abs() > 1e9)
        {
            return Err("expected a distinct pose within ±1e9 m".into());
        }
        if self.frames.is_some_and(|n| !(1..=240).contains(&n)) {
            return Err("expected 1..240 travel frames".into());
        }
        let frames = match profile {
            Some(p) => p.append(from, to, self.frames.unwrap_or(1), fps)?,
            None => {
                let n = self.frames.ok_or("specify frames or set payload limits")?;
                if (to.angle - from.angle).abs() > 90. * n as f64 {
                    return Err("turn at most 90° per frame".into());
                }
                n
            }
        };
        if points.len() + frames > 241 {
            return Err("expected at most 240 total travel frames per payload".into());
        }
        for k in 1..frames {
            let u = k as f64 / frames as f64;
            let f = if profile.is_some() { progress(u) } else { u };
            points.push(Pose {
                offset: std::array::from_fn(|a| {
                    from.offset[a] + (to.offset[a] - from.offset[a]) * f
                }),
                angle: from.angle + (to.angle - from.angle) * f,
            });
        }
        points.push(to);
        Ok(())
    }
}

impl Payload {
    pub(super) fn path(&self, parts: BTreeSet<String>, fps: u32) -> Result<Path, String> {
        let turn = self.turn.map(super::Turn::normalized).transpose()?;
        let mut points = vec![Pose::START];
        let mut stops = Vec::new();
        let mut profile = self.limits.map(Profile::new);
        let mut magnitude =
            turn.map_or(0., |t| t.pivot.into_iter().map(f64::abs).fold(0., f64::max));
        for (i, w) in self.waypoints.iter().enumerate() {
            w.sample(&mut points, &mut profile, turn.is_some(), fps)
                .map_err(|e| format!("{} waypoint {}: {e}", self.id, i + 1))?;
            stops.push(points.len() - 1);
            magnitude = w.offset.into_iter().map(f64::abs).fold(magnitude, f64::max);
        }
        Ok(Path {
            id: self.id.clone(),
            parts,
            points,
            turn,
            stops,
            magnitude,
            profile,
        })
    }
}
