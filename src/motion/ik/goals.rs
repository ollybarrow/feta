//! Fit only the requested stops. The joint planner owns all travel between them.
use super::{step, Chain, Plan, Pose, Request, Rig};
use crate::motion::transform::ID;
use serde::{de::Error, Deserialize, Deserializer};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

type Stop = (f64, Vec<f64>);
pub(in crate::motion) struct Goals(Request);

pub(in crate::motion) enum Access {
    Direct,
    NeedsRoute,
    Blocked(Value),
}

/// Reuse the IK input vocabulary without allowing nested plans or path settings.
pub(in crate::motion) fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Goals>, D::Error> {
    let mut data = Map::deserialize(d)?;
    for key in ["controls", "plan", "ease", "refine"] {
        if data.contains_key(key) {
            return Err(D::Error::custom(format!("unexpected goals field {key}")));
        }
    }
    data.insert("controls".into(), json!([]));
    data.insert("plan".into(), Value::Null);
    let r = serde_json::from_value(Value::Object(data)).map_err(D::Error::custom)?;
    Ok(Some(Goals(r)))
}

impl Goals {
    fn target(&self, i: usize) -> Pose {
        let [_, x, y, z] = self.0.targets[i];
        Pose {
            point: [x, y, z],
            rotation: self.0.orientations.as_ref().map_or(ID, |q| q[i]),
        }
    }

    pub(in crate::motion) fn solve(
        &mut self,
        plan: &Plan,
        rig: &Rig,
        controls: &[String],
        guesses: &[Vec<f64>],
        report: &mut Value,
        mut access: impl FnMut(Option<&Vec<f64>>, &Vec<f64>) -> Result<Access, String>,
    ) -> Result<Option<Vec<Stop>>, String> {
        self.0.controls = controls.to_vec();
        self.0.validate(plan)?;
        let r = &self.0;
        if r.targets.len() > 256
            || r.targets
                .windows(2)
                .any(|w| w[0][0] as f32 >= w[1][0] as f32)
        {
            return Err("use 2..256 goal times distinct at glTF precision".into());
        }
        let mut chain = Chain::new(r, plan, rig)?;
        let joints: Vec<_> = controls
            .iter()
            .map(|id| plan.joints.iter().find(|j| &j.id == id).unwrap())
            .collect();
        let mut goals = json!({"method":"damped_least_squares","part":r.part,"point":r.point,
            "targets":r.targets,"tolerance":r.tolerance,"samples":[],"pass":false,"maxError":0.});
        if let Some(q) = &r.orientations {
            goals["orientations"] = json!(q);
            goals["angleTolerance"] = json!(r.angle_tolerance);
            goals["maxAngleError"] = json!(0.);
        }
        let mut stops: Vec<Stop> = Vec::new();
        let mut work = 0;
        for (i, &[time, ..]) in r.targets.iter().enumerate() {
            let target = self.target(i);
            let hint = joints.iter().map(|j| j.sample(time)).collect::<Vec<_>>();
            let prior = stops.last().map(|(_, v)| v);
            let seeds = prior.into_iter().chain([&hint]).chain(guesses);
            let mut best: Option<step::Fit> = None;
            let mut rejected = None;
            let mut fallback = None;
            let mut attempts = 0;
            let mut iterations = 0;
            for seed in seeds {
                // A warm start here is only a guess. Do not impose the per-frame
                // rotation cap. Both direct and routed clips split large turns.
                chain.seed.clone_from(seed);
                for (x, b) in chain.seed.iter_mut().zip(&chain.bounds) {
                    *x = x.clamp(b.low, b.high);
                }
                let fit = step::fit(&chain, time, target, None, r);
                attempts += 1;
                iterations += fit.iterations;
                work += (1 + fit.iterations) * plan.joints.len();
                if !fit.error.cost.is_finite() || work > 5_000_000 {
                    return Err("goal solver numerical or iteration budget exceeded".into());
                }
                if fit.error.passes(r) {
                    match access(prior, &fit.q)? {
                        Access::Direct => {
                            fallback = Some(fit);
                            break;
                        }
                        Access::NeedsRoute => {
                            fallback.get_or_insert(fit);
                        }
                        Access::Blocked(hit) => {
                            rejected.get_or_insert((fit, hit));
                        }
                    }
                    continue;
                }
                if best.as_ref().is_none_or(|b| fit.error.cost < b.error.cost) {
                    best = Some(fit);
                }
            }
            let (fit, obstacle) = match (fallback, rejected) {
                (Some(fit), _) => (fit, None),
                (_, Some((fit, hit))) => (fit, Some(hit)),
                _ => (best.ok_or("no goal candidates")?, None),
            };
            let pass = obstacle.is_none() && fit.error.passes(r);
            let values: BTreeMap<_, _> = controls.iter().zip(&fit.q).collect();
            let mut sample = json!({"time":time,"target":target.point,"actual":fit.actual.point,
                "error":fit.error.distance,"values":values,"iterations":iterations,"attempts":attempts,"pass":pass});
            goals["maxError"] = json!(fit.error.distance.max(goals["maxError"].as_f64().unwrap()));
            if r.orientations.is_some() {
                sample["targetOrientation"] = json!(target.rotation);
                sample["actualOrientation"] = json!(fit.actual.rotation);
                sample["angleError"] = json!(fit.error.degrees);
                goals["maxAngleError"] = json!(fit
                    .error
                    .degrees
                    .max(goals["maxAngleError"].as_f64().unwrap()));
            }
            goals["samples"].as_array_mut().unwrap().push(sample);
            if !pass {
                report["goals"] = goals;
                if let Some(hit) = obstacle {
                    report["status"] = json!("blocked");
                    report["blocked"] = json!({"stop":i,"time":time,"witness":hit});
                } else {
                    report["status"] = json!("unreachable");
                    report["unreachable"] = json!({"stop":i,"time":time});
                }
                return Ok(None);
            }
            stops.push((time, fit.q));
        }
        goals["pass"] = json!(true);
        report["goals"] = goals;
        Ok(Some(stops))
    }

    // Only the replay clock changes. IK chose poses at the requested times.
    pub(in crate::motion) fn retime(&mut self, arrivals: &[f64]) {
        for (target, &time) in self.0.targets.iter_mut().zip(arrivals) {
            target[0] = time;
        }
    }

    pub(in crate::motion) fn verify(&self, rig: &Rig) -> Result<(), String> {
        let r = &self.0;
        let owner = rig.owners[&r.part];
        for (i, &[time, ..]) in r.targets.iter().enumerate() {
            let k = rig.times.partition_point(|t| *t < time);
            if rig.times.get(k) != Some(&time) {
                return Err("missing goal in baked timeline".into());
            }
            let actual = Pose::replay(r, rig, owner, k);
            if !self.target(i).residual(actual, r.weight()).passes(r) {
                return Err(format!("joint route misses goal at {time}s on replay"));
            }
        }
        Ok(())
    }
}
