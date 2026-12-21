//! Plan coordinated hinge and slider moves around declared surface obstacles.
mod route;
mod search;
mod space;
mod sweep;
mod timing;
mod world;

use super::{editor, ik::goals, plan::Ease, Targets};
use crate::{
    glb,
    inspect::import::Imported,
    project::{self, Snapshot},
};
use serde::Deserialize;
use serde_json::{json, Value};

type Pose = Vec<f64>;

pub struct Solution {
    pub seed: Value,
    pub motion: Option<Value>,
    pub report: Value,
    pub substeps: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    plan: Value,
    controls: Vec<String>,
    #[serde(default, deserialize_with = "goals::read")]
    goals: Option<goals::Goals>,
    #[serde(default)]
    ease: Ease,
    timing: Option<timing::Timing>,
    #[serde(default = "iterations")]
    iterations: usize,
    #[serde(default = "substeps")]
    substeps: usize,
}

fn iterations() -> usize {
    512
}
fn substeps() -> usize {
    4
}

pub fn native(source: &Snapshot, request: Value) -> Result<Solution, String> {
    let session = project::portable_session(source)?;
    let base = glb::packed(&session.meshes())?;
    solve(Targets::Native(source), &base, request)
}

pub fn imported(source: &Imported, request: Value) -> Result<Solution, String> {
    let nodes = source.meshes.iter().map(|m| (m.name.as_str(), m)).collect();
    solve(Targets::Imported(nodes), &source.base, request)
}

fn solve(source: Targets<'_>, bytes: &[u8], request: Value) -> Result<Solution, String> {
    if !request.is_object() {
        return Err("expected a joint route request object".into());
    }
    timing::check_shape(&request)?;
    let mut r: Request =
        serde_json::from_value(request).map_err(|e| format!("joint route: {e}"))?;
    if !(1..=12).contains(&r.controls.len())
        || !(1..=4096).contains(&r.iterations)
        || !(1..=16).contains(&r.substeps)
    {
        return Err("use 1..12 controls, 1..4096 iterations and 1..16 substeps".into());
    }
    let (mut seed, plan, rig) = editor::prepare(&source, r.plan.take())?;
    let space = space::Space::new(&plan, &rig, &r.controls)?;
    if let Some(spec) = &r.timing {
        r.ease = Ease::Smooth;
        spec.validate(&r.controls, &rig, &space)?;
    }
    let mut world = world::World::new(&source, bytes, &plan, &rig, space)?;
    let mut report = json!({"method":"rrt_connect","controls":r.controls,"bounds":world.space.bounds,
        "iterations":r.iterations,"substeps":r.substeps,"legs":[],
        "stops":[],
        "scope":"Declared surface pairs only. Joint-space motion bounds and sampled playback do not certify physical safety."});
    let mut plan_route = || {
        let stops = if let Some(goals) = &mut r.goals {
            let bounds = &world.space.bounds;
            let mut guesses = vec![bounds.iter().map(|[a, b]| (a + b) * 0.5).collect()];
            // Opposite limit combinations help redundant actuators share a stroke.
            for parity in [0, 1] {
                guesses.push(
                    bounds
                        .iter()
                        .enumerate()
                        .map(|(i, b)| b[(i + parity) % 2])
                        .collect(),
                );
            }
            guesses.extend((1..=8).map(|i| search::sample(i, bounds)));
            // Prefer a directly reachable IK branch. Keep the first valid
            // endpoint as a fallback for RRT-Connect when all require detours.
            let access = |prev: Option<&Pose>, q: &Pose| {
                use goals::Access;
                if !world.valid(q)? {
                    return Ok(Access::Blocked(world.witness.clone()));
                }
                if let Some(p) = prev {
                    if !world.edge(p, q)? {
                        return Ok(Access::NeedsRoute);
                    }
                }
                Ok(Access::Direct)
            };
            let Some(stops) =
                goals.solve(&plan, &rig, &r.controls, &guesses, &mut report, access)?
            else {
                return Ok(None);
            };
            seed = route::direct(&source, &plan, seed.clone(), &stops, &world.space, &r)?;
            stops
        } else {
            space::stops(&plan, &r.controls)?
        };
        report["stops"] = json!(stops
            .iter()
            .map(|(t, q)| json!({"time":t,"values":q}))
            .collect::<Vec<_>>());
        route::plan_path(&mut world, &stops, &r, &mut report)
    };
    let mut path = match plan_route() {
        Ok(path) => path,
        Err(message) if world.exhausted => {
            report["status"] = json!("exhausted");
            report["reason"] = json!(message);
            None
        }
        Err(e) => return Err(e),
    };
    if let (Some(spec), Some(found)) = (&r.timing, &mut path) {
        if let Some(times) = spec.schedule(found, &world.space, &rig, plan.fps, &mut report)? {
            if let Some(goals) = &mut r.goals {
                goals.retime(&times);
            }
        } else {
            report["status"] = json!("timing_failed");
            path = None;
        }
    }
    let motion = match path {
        Some(found) => route::bake(
            &source,
            bytes,
            &plan,
            seed.clone(),
            found.keys,
            &r,
            &mut report,
        )?,
        None => None,
    };
    report["posesTested"] = json!(world.samples);
    report["pass"] = json!(motion.is_some());
    Ok(Solution {
        seed,
        motion,
        report,
        substeps: r.substeps,
    })
}
