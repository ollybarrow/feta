mod assembly;
mod modeler;
mod plan;
mod worker;

use crate::agent::{Agent, Provider};
pub use assembly::assemble;
pub(crate) use assembly::source_bytes;
use assembly::Assembly;
use feta::operations::Fault;
use modeler::JobStatus;
pub(crate) use plan::portable_id;
use plan::Plan;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};
use worker::Worker;

const PARALLELISM: usize = 4;

fn save_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().expect("project directory"))?;
    file.write_all(bytes)?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn save_json(path: &Path, value: &impl Serialize) -> Result<(), Fault> {
    let bytes = assembly::source_bytes(value)?
        .ok_or_else(|| format!("{} exceeds 8 MiB", path.display()))?;
    save_bytes(path, &bytes)?;
    Ok(())
}

fn model_jobs(
    worker: &Worker<'_>,
    brief: &str,
    plan: &Plan,
    jobs: &Path,
) -> (Vec<JobStatus>, Result<Assembly, Fault>) {
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::sync_channel(0);
    let mut assembly = Ok(Assembly::new(&plan.name));
    let mut reports = Vec::with_capacity(plan.jobs.len());
    thread::scope(|scope| {
        for _ in 0..PARALLELISM.min(plan.jobs.len()) {
            let sender = sender.clone();
            let next = &next;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = plan.jobs.get(index) else {
                    break;
                };
                let (status, session) =
                    std::panic::catch_unwind(|| modeler::run(worker, brief, plan, job, jobs))
                        .unwrap_or_else(|_| {
                            (
                                JobStatus::failed(job, 0, "worker thread panicked".into()),
                                None,
                            )
                        });
                if sender.send((index, status, session)).is_err() {
                    break;
                }
            });
        }
        drop(sender);
        for (index, status, session) in receiver {
            if let (Ok(builder), Some(session)) = (&mut assembly, session) {
                if let Err(error) = builder.insert(index, session) {
                    assembly = Err(error);
                }
            }
            reports.push((index, status));
        }
    });
    reports.sort_unstable_by_key(|(index, _)| *index);
    (
        reports.into_iter().map(|(_, status)| status).collect(),
        assembly,
    )
}

fn finish(
    dir: &Path,
    dest: &Path,
    assembly: &Assembly,
) -> Result<Option<std::path::PathBuf>, Fault> {
    let scene = if let Some(bytes) = assembly.joined_source()? {
        fs::write(dir.join("scene.json"), bytes)?;
        Some(dest.join("scene.json"))
    } else {
        None
    };
    assembly.write(&dir.join("model.glb"))?;
    assembly.write(&dir.join("preview.png"))?;
    Ok(scene)
}

const USAGE: &str = "feta team BRIEF -o NEW_DIR [--agent codex|claude] [--model MODEL]
feta team BRIEF -o NEW_DIR -- WORKER [ARG...]

Use --agent or FETA_AGENT to choose the planner and component modelers.
Codex is the default. A custom worker receives one JSON request on stdin
and returns its result on stdout. See docs/studio.md.";

pub fn cli(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":USAGE}));
    }
    let (brief, mut rest) = args.split_first().ok_or(USAGE)?;
    let (mut output, mut agent, mut model) = (None, None, None);
    while let [flag, value, more @ ..] = rest {
        match flag.as_str() {
            "--" => {
                if agent.is_some() || model.is_some() {
                    return Err("choose a named agent or a custom team worker".into());
                }
                if value.is_empty() {
                    return Err(USAGE.into());
                }
                return run(
                    brief,
                    output.ok_or(USAGE)?,
                    &Worker::External {
                        program: value,
                        args: more,
                    },
                );
            }
            "-o" if output.is_none() => output = Some(value.as_str()),
            "--agent" if agent.is_none() => agent = Some(value.as_str()),
            "--model" if model.is_none() => model = Some(value.as_str()),
            _ => return Err(USAGE.into()),
        }
        rest = more;
    }
    if !rest.is_empty() {
        return Err(USAGE.into());
    }
    let output = output.ok_or(USAGE)?;
    let agent = Agent::resolve(agent, model, None)?;
    if agent.provider == Provider::Custom {
        return Err("use feta team BRIEF -o NEW_DIR -- WORKER [ARG...] for a custom worker".into());
    }
    run(brief, output, &Worker::Builtin(agent))
}

fn run(brief: &str, output: &str, worker: &Worker<'_>) -> Result<Value, Fault> {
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
        .prefix(".feta-incomplete-")
        .tempdir_in(parent)?;
    let jobs = tmp.path().join("jobs");
    fs::create_dir(&jobs)?;
    let plan = plan::request(brief, worker)?;
    save_json(&tmp.path().join("plan.json"), &plan)?;
    let (reports, assembly) = model_jobs(worker, brief, &plan, &jobs);
    let failures: Vec<_> = reports
        .iter()
        .filter_map(|r| {
            r.error
                .as_ref()
                .map(|error| format!("{} ({} attempts): {error}", r.id, r.attempts))
        })
        .collect();
    let result = (|| {
        if !failures.is_empty() {
            return Err(Fault::from(failures.join("; ")));
        }
        let scene = finish(tmp.path(), &dest, &assembly?)?;
        save_json(
            &tmp.path().join("status.json"),
            &json!({"status":"complete","jobs":reports}),
        )?;
        if dest.try_exists()? {
            return Err(Fault::from(format!(
                "output already exists: {}",
                dest.display()
            )));
        }
        fs::rename(tmp.path(), &dest)?;
        Ok(scene)
    })();
    let scene = match result {
        Ok(scene) => scene,
        Err(error) => {
            let path = tmp.keep();
            let mut message = format!("{}; incomplete project: {}", error.message, path.display());
            for output in ["scene.json", "model.glb", "preview.png", "status.json"] {
                if let Err(e) = fs::remove_file(path.join(output)) {
                    if e.kind() != io::ErrorKind::NotFound {
                        message.push_str(&format!("; could not remove {output}: {e}"));
                    }
                }
            }
            if let Err(e) = save_json(
                &path.join("status.json"),
                &json!({"status":"incomplete","jobs":reports,"error":error.message}),
            ) {
                message.push_str(&format!("; could not save status.json: {}", e.message));
            }
            return Err(Fault { message, ..error });
        }
    };
    Ok(
        json!({"jobs":plan.jobs.len(),"scene":scene,"model":dest.join("model.glb"),
        "preview":dest.join("preview.png"),"plan":dest.join("plan.json"),"status":dest.join("status.json")}),
    )
}
