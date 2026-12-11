mod assembly;
mod plan;
mod worker;

pub use assembly::assemble;
use assembly::Assembly;
use feta::{model::Scene, operations::Fault, protocol};
use plan::{Job, Plan};
use serde::Serialize;
use serde_json::{json, Value};
use std::{env, fs, path::Path, thread};

const PARALLELISM: usize = 4;
const MODELER: &str = "You are a component modeler. Create only your assigned geometry in the shared world coordinates and palette. Return one JSON object matching the supplied Feta scene schema. Use concise unique local part names. Respect ownership of neighboring components. Output real geometry with positive dimensions, at least one part, and no prose.";

fn save_json(path: &Path, value: &impl Serialize) -> Result<(), Fault> {
    let bytes = assembly::source_bytes(value)?
        .ok_or_else(|| format!("{} exceeds 8 MiB", path.display()))?;
    fs::write(path, bytes)?;
    Ok(())
}

fn component(worker_args: &[String], brief: &str, plan: &Plan, job: &Job) -> Result<Scene, Fault> {
    let request = json!({"role":"modeler","instructions":MODELER,"brief":brief,
        "job":job,"plan":plan,"schema":protocol::schema()});
    let result =
        worker::call(worker_args, &request).map_err(|err| format!("worker {}: {err}", job.id))?;
    let scene: Scene = serde_json::from_value(result)
        .map_err(|err| format!("worker {} returned an invalid scene: {err}", job.id))?;
    if scene.parts.is_empty() {
        return Err(format!("worker {} returned no parts", job.id).into());
    }
    Ok(scene)
}

pub fn run(brief: &str, output: &str, worker_args: &[String]) -> Result<Value, Fault> {
    if brief.trim().is_empty() {
        return Err("give the team a modeling brief".into());
    }
    let dest = env::current_dir()?.join(output);
    if dest.try_exists()? {
        return Err(format!("output already exists: {}", dest.display()).into());
    }
    let parent = dest.parent().ok_or("choose a new output directory")?;
    fs::create_dir_all(parent)?;
    let tmp = tempfile::Builder::new()
        .prefix(".feta-team-")
        .tempdir_in(parent)?;
    let jobs = tmp.path().join("jobs");
    fs::create_dir(&jobs)?;
    let plan = plan::request(brief, worker_args)?;
    save_json(&tmp.path().join("plan.json"), &plan)?;
    let mut assembled = Assembly::new(&plan.name);
    for group in plan.jobs.chunks(PARALLELISM) {
        let results = thread::scope(|scope| {
            let handles: Vec<_> = group
                .iter()
                .map(|job| scope.spawn(|| component(worker_args, brief, &plan, job)))
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .map_err(|_| Fault::from("component worker thread failed"))?
                })
                .collect::<Result<Vec<_>, Fault>>()
        })?;
        for (job, scene) in group.iter().zip(results) {
            save_json(&jobs.join(format!("{}.json", job.id)), &scene)?;
            assembled.add(&job.id, scene)?;
        }
    }
    let scene_path = if let Some(bytes) = assembled.joined_source()? {
        fs::write(tmp.path().join("scene.json"), bytes)?;
        Some(dest.join("scene.json"))
    } else {
        None
    };
    assembled.write(&tmp.path().join("model.glb"))?;
    assembled.write(&tmp.path().join("preview.png"))?;
    // One directory rename publishes all outputs together. Concurrent builds aimed
    // at the same destination cannot replace another completed, nonempty build.
    fs::rename(tmp.path(), &dest)?;
    Ok(
        json!({"jobs":plan.jobs.len(),"scene":scene_path,"model":dest.join("model.glb"),
        "preview":dest.join("preview.png"),"plan":dest.join("plan.json")}),
    )
}
