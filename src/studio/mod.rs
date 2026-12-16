mod agent;
mod artifacts;
mod assembly;
mod author;
mod backend;
mod blender;
mod checkpoints;
pub(crate) mod control;
mod design;
mod focal;
pub(crate) mod ideas;
mod options;
mod parallel;
mod prompts;
pub(crate) mod quality;
mod registration;
mod review;
mod rounds;
mod survey;

use agent::Task;
use feta::operations::Fault;
use options::Options;
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

fn save(path: &Path, value: &Value) -> Result<(), Fault> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("missing parent")?)?;
    serde_json::to_writer_pretty(&mut temp, value)?;
    temp.write_all(b"\n")?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

struct Studio<'a> {
    root: &'a Path,
    opts: &'a Options,
}

impl Studio<'_> {
    fn status(&self, mut value: Value) -> Result<(), Fault> {
        quality::annotate(self.opts, &mut value);
        save(&self.root.join("status.json"), &value)
    }

    fn produce(&self) -> Result<Value, Fault> {
        let source = self.root.join("source");
        let rounds = self.root.join("rounds");
        if !self.opts.quality.seeded {
            fs::create_dir(&source)?;
        }
        fs::create_dir(source.join(".studio-inputs"))?;
        fs::create_dir(&rounds)?;
        if let Some(plan) = &self.opts.measurements {
            save(
                &source.join(".studio-inputs/measurements.json"),
                &serde_json::to_value(plan)?,
            )?;
        }
        let revision = self.opts.control.revision()?;
        let (current, revision) = if let Some(team) = &self.opts.team {
            self.status(json!({"status":"running","phase":"components","jobs":team.jobs.len(),"revision":revision}))?;
            let revision = parallel::assemble(self.opts, team, self.root, &source)?;
            let dir = rounds.join("01");
            fs::create_dir(&dir)?;
            artifacts::rebuild_notes(&source)?;
            (author::capture(self.opts, &source, &dir)?, revision)
        } else if self.opts.quality.seeded {
            self.status(json!({"status":"running","phase":"seed","revision":revision}))?;
            let dir = rounds.join("seed");
            fs::create_dir(&dir)?;
            (author::capture(self.opts, &source, &dir)?, revision)
        } else {
            self.status(json!({"status":"running","phase":"author","revision":revision}))?;
            author::run(self.opts, &source, &rounds)?
        };
        self.rounds(&source, current, revision)
    }

    fn failed(&self, e: &Fault) {
        // Only these two files denote an approved handoff. Preserve all round diagnostics.
        for name in ["model.glb", "preview.png"] {
            let _ = fs::remove_file(self.root.join(name));
        }
        let status = fs::read(self.root.join("status.json"))
            .ok()
            .and_then(|s| serde_json::from_slice::<Value>(&s).ok());
        if status.as_ref().is_none_or(|s| s["status"] != "unapproved") {
            let _ = self.status(json!({"status":"failed","code":e.code,"error":e.message,
                "project":self.root,"last_stage":status}));
        }
    }
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    quality::run(options::parse(args)?)
}

fn reserve(opts: &Options) -> Result<std::path::PathBuf, Fault> {
    let dest = std::env::current_dir()?.join(&opts.output);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(&dest)
        .map_err(|e| format!("could not reserve new project {}: {e}", dest.display()))?;
    Ok(dest.canonicalize()?)
}

fn run_once(mut opts: Options) -> Result<Value, Fault> {
    let root = reserve(&opts)?;
    opts.control.open(&root)?;
    let snapshot = opts
        .snapshot_inputs(&root)
        .and_then(|()| survey::prepare(&mut opts, &root));
    if let Err(e) = snapshot {
        let _ = opts.control.close();
        Studio {
            root: &root,
            opts: &opts,
        }
        .failed(&e);
        return Err(e);
    }
    produce_at(&opts, &root)
}

fn produce_at(opts: &Options, root: &Path) -> Result<Value, Fault> {
    let studio = Studio { root, opts };
    let result = studio.produce();
    if let Err(e) = &result {
        if opts.control.is_root(root) {
            let _ = opts.control.close();
        }
        studio.failed(e);
    }
    result
}
