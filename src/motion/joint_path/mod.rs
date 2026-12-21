//! Plan coordinated hinge and slider moves around declared surface obstacles.
mod route;
mod search;
mod space;
mod sweep;
mod world;

use super::{editor, plan::Ease, Targets};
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
    #[serde(default)]
    ease: Ease,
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
    let mut r: Request =
        serde_json::from_value(request).map_err(|e| format!("joint route: {e}"))?;
    if !(1..=12).contains(&r.controls.len())
        || !(1..=4096).contains(&r.iterations)
        || !(1..=16).contains(&r.substeps)
    {
        return Err("use 1..12 controls, 1..4096 iterations and 1..16 substeps".into());
    }
    let (seed, plan, rig) = editor::prepare(&source, r.plan.take())?;
    let space = space::Space::new(&plan, &rig, &r.controls)?;
    let stops = space::stops(&plan, &r.controls)?;
    let mut world = world::World::new(&source, bytes, &plan, &rig, space)?;
    let mut report = json!({"method":"rrt_connect","controls":r.controls,"bounds":world.space.bounds,
        "iterations":r.iterations,"substeps":r.substeps,"legs":[],
        "stops":stops.iter().map(|(t,q)|json!({"time":t,"values":q})).collect::<Vec<_>>(),
        "scope":"Declared surface pairs only. Joint-space motion bounds and sampled playback do not certify physical safety."});
    let motion = match route::plan_path(&mut world, &stops, &r, &mut report) {
        Ok(Some(keys)) => route::bake(&source, bytes, &plan, seed.clone(), keys, &r, &mut report)?,
        Ok(None) => None,
        Err(message) if world.exhausted => {
            report["status"] = json!("exhausted");
            report["reason"] = json!(message);
            None
        }
        Err(e) => return Err(e),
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
