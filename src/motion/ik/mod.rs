//! Position inverse kinematics on Feta's existing hinge and slider timelines.
mod chain;
mod refine;
mod request;
mod step;

use super::{
    editor,
    plan::{Ease, Joint, Kind},
    transform::{len, sub, V},
    Plan, Rig, Targets,
};
use crate::{inspect::import::Imported, project::Snapshot};
use chain::Chain;
use request::Request;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct Solution {
    pub seed: Value,
    pub motion: Option<Value>,
    pub report: Value,
}

pub fn native(source: &Snapshot, request: Value) -> Result<Solution, String> {
    solve(Targets::Native(source), request)
}

pub fn imported(source: &Imported, request: Value) -> Result<Solution, String> {
    let nodes = source.meshes.iter().map(|m| (m.name.as_str(), m)).collect();
    solve(Targets::Imported(nodes), request)
}

fn solve(source: Targets<'_>, spec: Value) -> Result<Solution, String> {
    let mut r: Request = serde_json::from_value(spec).map_err(|e| format!("IK request: {e}"))?;
    let (seed, plan, rig) = editor::prepare(&source, r.plan.take())?;
    let mut times = r.times(&plan)?;
    let chain = Chain::new(&r, &plan, &rig)?;
    let mut work = 0;
    let mut playback = vec![];
    for round in 0..=6 {
        if times.len() > 4096 || times.len() * r.controls.len() > 40_000 {
            return Err(
                "IK refinement budget exceeded, shorten the clip or relax tolerance".into(),
            );
        }
        let mut samples = Vec::new();
        let mut tracks = vec![Vec::new(); r.controls.len()];
        let mut prior = None;
        let mut max_error = 0f64;
        let mut pass = true;

        let planned = times.len();
        for &time in &times {
            let target = r.target(time);
            let fit = step::fit(&chain, time, target, prior.as_deref(), r.tolerance);
            work += fit.iterations * plan.joints.len();
            if !fit.error.is_finite() || work > 5_000_000 {
                return Err("IK numerical or iteration budget exceeded".into());
            }
            let values: BTreeMap<_, _> = r.controls.iter().zip(&fit.q).collect();
            samples.push(json!({"time":time,"target":target,"actual":fit.actual,
            "error":fit.error,"values":values,"iterations":fit.iterations}));
            max_error = max_error.max(fit.error);
            if fit.error > r.tolerance {
                pass = false;
                break;
            }
            for (track, &x) in tracks.iter_mut().zip(&fit.q) {
                track.push([time, x]);
            }
            prior = Some(fit.q);
        }
        let mut motion = None;
        if pass {
            let mut raw = seed.clone();
            for (i, j) in plan.joints.iter().enumerate() {
                if let Some(k) = r.controls.iter().position(|id| id == &j.id) {
                    raw["joints"][i]["keys"] = json!(tracks[k]);
                    raw["joints"][i]["ease"] = json!("linear");
                }
            }
            // Verify the baked plan through the production rig before offering it
            // for replay. This catches invalid drives, turns and precision loss.
            let (_, applied, baked) = editor::prepare(&source, raw.clone())?;
            if baked.times != times {
                return Err("replay changed IK sample times".into());
            }
            let owner = baked.owners[&r.part];
            for (i, &t) in times.iter().enumerate() {
                let actual = baked.frame(Some(owner), i).point(r.point);
                if len(sub(actual, r.target(t))) > r.tolerance {
                    return Err(format!("IK replay outside tolerance at {t}s"));
                }
            }
            if r.refine {
                playback.push(refine::inspect(&r, &applied, baked, &mut times)?);
                if times.len() > planned {
                    if round < 6 {
                        continue;
                    }
                    pass = false;
                }
            }
            motion = pass.then_some(raw);
        }
        let report = json!({"method":"damped_least_squares","part":r.part,"point":r.point,
        "controls":r.controls,"targets":r.targets,"samples":samples,"maxError":max_error,
        "tolerance":r.tolerance,"pass":pass,"sampleCount":samples.len(),"plannedSampleCount":planned,"playback":playback,
        "ease":if r.ease==Ease::Smooth {"smooth"} else {"linear"},
        "scope":"Point tracking at sampled times in metres. Plan checks and obstacles require separate verification."});
        return Ok(Solution {
            seed,
            motion,
            report,
        });
    }
    Err("IK refinement limit exceeded".into())
}
