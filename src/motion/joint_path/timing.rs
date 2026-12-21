//! Reallocate travel time after routing, keeping every checked configuration.
mod profile;
use super::{route::Path, space::Space};
use crate::motion::Rig;
use profile::{Channel, Need};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    #[default]
    Fixed,
    Stretch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Timing {
    #[serde(default)]
    mode: Mode,
    limits: BTreeMap<String, Limit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Limit {
    speed: f64,
    acceleration: f64,
}

// Serde also accepts positional structs and externally tagged unit variants.
// Require named rates and an explicit string before enabling a clock change.
pub(super) fn check_shape(request: &Value) -> Result<(), String> {
    let Some(timing) = request.get("timing") else {
        return Ok(());
    };
    if !timing.is_object() || timing.get("mode").is_some_and(|m| !m.is_string()) {
        return Err("expected timing object with optional mode string".into());
    }
    if let Some(limits) = timing["limits"].as_object() {
        if limits.values().any(|axis| !axis.is_object()) {
            return Err("use named speed and acceleration in timing limits".into());
        }
    }
    if request.get("ease").is_some_and(|e| e != "smooth") {
        return Err("timing requires smooth easing".into());
    }
    Ok(())
}

impl Timing {
    pub(super) fn validate(
        &self,
        controls: &[String],
        rig: &Rig,
        space: &Space,
    ) -> Result<(), String> {
        for id in controls {
            if !self.limits.contains_key(id) {
                return Err(format!("missing timing limits for {id}"));
            }
        }
        for (id, l) in &self.limits {
            let &index = rig
                .index
                .get(id)
                .ok_or_else(|| format!("unknown timing joint {id}"))?;
            if !space.axes[index].controlled {
                return Err(format!(
                    "timing joint {id} must be a control or its follower"
                ));
            }
            if !(l.speed > 0. && l.acceleration > 0.) {
                return Err(format!("use positive speed and acceleration for {id}"));
            }
        }
        Ok(())
    }

    pub(super) fn schedule(
        &self,
        path: &mut Path,
        space: &Space,
        rig: &Rig,
        fps: u32,
        report: &mut Value,
    ) -> Result<Option<Vec<f64>>, String> {
        if path.keys.len() * self.limits.len() > 40_000 {
            return Err("timing exceeds 40000 joint samples".into());
        }
        let mut axes = self
            .limits
            .iter()
            .map(|(id, limit)| Channel::new(id, limit, rig.index[id]))
            .collect::<Vec<_>>();
        for (_, pose) in &path.keys {
            let q = space.values(pose)?;
            for axis in &mut axes {
                axis.values.push(q[axis.index]);
            }
        }
        let mut needs = vec![Need::default(); path.keys.len() - 1];
        for axis in &axes {
            axis.constrain(&mut needs)?;
        }
        let requested: Vec<_> = path.stops.iter().map(|&i| path.keys[i].0).collect();
        let mut arrivals = vec![0.];
        let mut legs = Vec::new();
        let mut delay_frames = 0.;
        let mut pass = true;
        for (j, w) in path.stops.windows(2).enumerate() {
            let edges = &needs[w[0]..w[1]];
            let required: f64 = edges.iter().map(|e| e.seconds).sum();
            let longest = edges
                .iter()
                .max_by(|a, b| a.seconds.total_cmp(&b.seconds))
                .unwrap();
            let (a, b) = (requested[j], requested[j + 1]);
            let start = arrivals[j];
            let available = b - a;
            let fits = required <= available * (1. + 1e-12);
            if !fits && self.mode == Mode::Stretch {
                let extra = (required - available) * fps as f64;
                delay_frames += (extra - 1e-12).ceil().max(1.);
            }
            let end = b + delay_frames / fps as f64;
            if !required.is_finite() || !end.is_finite() {
                return Err("timing duration exceeds numeric range".into());
            }
            let ok = (fits || self.mode == Mode::Stretch) && end <= 120.;
            pass &= ok;
            legs.push(
                json!({"requestedStart":a,"requestedEnd":b,"start":start,"end":end,
                "required":required,"pass":ok,"segments":edges,
                "limiter":longest.id,"constraint":longest.constraint}),
            );
            arrivals.push(end);
            // Equal relative slack on every segment. A stationary leg is a hold.
            let mut elapsed = 0.;
            for (i, edge) in edges.iter().enumerate() {
                elapsed += edge.seconds;
                path.keys[w[0] + i + 1].0 = if i + 1 == edges.len() {
                    end
                } else {
                    start + (end - start) * (elapsed / required)
                };
            }
        }
        let mut timing = json!({"mode":self.mode,"pass":pass,"requestedDuration":requested.last(),
            "duration":arrivals.last(),"legs":legs});
        if !pass {
            timing["reason"] = json!(if *arrivals.last().unwrap() > 120. {
                "timed route exceeds the 120 second clip limit"
            } else {
                "required travel exceeds a fixed leg duration"
            });
            report["timing"] = timing;
            return Ok(None);
        }
        let times = path.keys.iter().map(|k| k.0).collect::<Vec<_>>();
        let mut profiles = Vec::new();
        for axis in axes {
            profiles.push(axis.report(&times, space.axes[axis.index].hinge)?);
        }
        timing["times"] = json!(times);
        timing["joints"] = Value::Array(profiles);
        for (i, t) in arrivals.iter().enumerate() {
            report["stops"][i]["scheduledTime"] = json!(t);
            if let Some(goals) = report.get_mut("goals") {
                goals["samples"][i]["scheduledTime"] = json!(t);
            }
        }
        report["timing"] = timing;
        Ok(Some(arrivals))
    }
}
