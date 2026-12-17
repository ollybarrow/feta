//! One independent agent call per editable concept. The parent builds every artifact.
mod gallery;
mod options;
use options::{reserve, Options, Source, USAGE};

use super::{backend::Backend, control::Control, save};
use crate::{agent::Agent, team::source_bytes};
use feta::{
    glb, inspect::Background, model::Scene, operations::Fault, preview, protocol, session::Session,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const DIRECTIONS: [(&str, &str); 4] = [
    ("Compact", "Minimize the footprint and part count. Combine functions in a simple, recognizable form."),
    ("Adjustable", "Explore a different layout with adaptable proportions, a visible joint or an adjustable interface."),
    ("Sculptural", "Explore a bold silhouette using curved volumes, negative space and asymmetry."),
    ("Modular", "Explore interchangeable or repeatable elements with visible, easy-to-understand connections."),
];

const PROMPT: &str = r##"Design ONE complete early 3D prototype for the brief in the task JSON. Honor the brief's constraints first. Use the assigned direction to change the structure and silhouette. Make every major junction physically plausible. No tool calls, file writes or research. Return only one JSON object, without Markdown:
{"title":"short design name","concept":"one sentence explaining the design","tradeoff":"one specific limitation","scene":{"version":1,"name":"design name","parts":[{"name":"base","color":"#246358","shape":{"type":"box","center":[0,0.01,0],"size":[0.14,0.02,0.1]}}]}}
Use the supplied scene schema. Work in metres, Y up, with the front toward +Z. The preview looks from +X,+Y,+Z. Aim for 6–18 uniquely named parts, clear proportions and a restrained palette. Use simple boxes, ellipsoids, lofts or lathes with 16–28 segments. A cylinder can use a loft with two rings, each with a 3D center and a pair of positive radii in radius. Skip textures, fine details, engineering claims and production drawings.
"##;

#[derive(Deserialize)]
struct Idea {
    title: String,
    concept: String,
    tradeoff: String,
    scene: Scene,
}

fn reply(
    opts: &Options<'_>,
    control: &Control,
    root: &Path,
    id: &str,
    direction: &str,
    guidance: &str,
) -> Result<Vec<u8>, Fault> {
    match &opts.source {
        Source::Replies(dir) => {
            let path = dir.join(format!("{id}.json"));
            if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                return Err(format!("expected a regular file at {}", path.display()).into());
            }
            let mut bytes = Vec::new();
            File::open(path)?
                .take((1 << 20) + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > 1 << 20 {
                return Err("idea reply exceeds 1 MiB".into());
            }
            Ok(bytes)
        }
        Source::Agents(agent, _) => {
            let cwd = tempfile::Builder::new().prefix("feta-idea-").tempdir()?;
            let workdir = cwd.path().canonicalize()?;
            let log = root.join("agents").join(format!("{id}.log"));
            let backend = Backend {
                agent,
                cwd: &workdir,
                log: &log,
                images: &[],
                modeler: false,
                research: false,
            };
            let task = json!({"role":"idea", "brief":opts.brief, "id":id, "count":opts.count,
                "direction":direction, "guidance":guidance, "schema":protocol::schema()});
            let (mut cmd, capture) = backend.prepare(&task, PROMPT.to_owned())?;
            cmd.stderr(File::create(&log)?);
            let status = control.execute(&mut cmd, 0, "idea", false)?;
            Ok(backend.result(status, capture)?.into_bytes())
        }
    }
}

fn build(root: &Path, id: &str, direction: &str, bytes: &[u8]) -> Result<Value, Fault> {
    let idea: Idea = serde_json::from_value(protocol::parse_unique(bytes)?)?;
    if [&idea.title, &idea.concept, &idea.tradeoff]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return Err("expected a title, concept and tradeoff".into());
    }
    if idea.scene.parts.is_empty() {
        return Err("the prototype has no parts".into());
    }
    let source = source_bytes(&idea.scene)?.ok_or("editable prototype exceeds 8 MiB")?;
    let mut session = Session::default();
    session.load(idea.scene)?;
    let meshes = session.meshes();
    let (model, triangles, _) = glb::packed_with_counts(&meshes)?;
    let image = preview::png_with_background(&meshes, "iso", 512, Background::Transparent)?;
    let tmp = tempfile::tempdir_in(root)?;
    fs::write(tmp.path().join("scene.json"), source)?;
    fs::write(tmp.path().join("model.glb"), model)?;
    fs::write(tmp.path().join("preview.png"), image)?;
    fs::rename(tmp.path(), root.join(id))?;
    Ok(
        json!({"id":id,"direction":direction,"status":"ready","title":idea.title,
        "concept":idea.concept,"tradeoff":idea.tradeoff,"parts":meshes.len(),"triangles":triangles,
        "scene":format!("{id}/scene.json"),"model":format!("{id}/model.glb"),"preview":format!("{id}/preview.png")}),
    )
}

pub(crate) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":USAGE}));
    }
    let opts = Options::parse(args)?;
    let root = reserve(opts.output)?;
    let mut control = Control::default();
    let provider = match &opts.source {
        Source::Agents(agent, seconds) => {
            let logs = root.join("agents");
            fs::create_dir(&logs)?;
            control.open(&logs)?;
            control.limit(opts.count, *seconds);
            agent.name()
        }
        Source::Replies(_) => "collected",
    };
    let ideas = thread::scope(|scope| {
        let mut jobs = Vec::with_capacity(opts.count);
        for (index, &(direction, guidance)) in DIRECTIONS[..opts.count].iter().enumerate() {
            let id = format!("{:02}", index + 1);
            let (opts, control, root) = (&opts, &control, root.as_path());
            let job = scope.spawn(move || {
                let bytes = reply(opts, control, root, &id, direction, guidance)?;
                build(root, &id, direction, &bytes)
            });
            jobs.push((direction, job));
        }
        jobs.into_iter()
            .enumerate()
            .map(|(index,(direction,job))| {
                job.join().unwrap_or_else(|_| Err("idea worker panicked".into())).unwrap_or_else(|e| {
                    json!({"id":format!("{:02}",index+1),"direction":direction,"status":"failed",
                        "error":e.message.chars().take(1024).collect::<String>()})
                })
            })
            .collect::<Vec<_>>()
    });
    if matches!(opts.source, Source::Agents(..)) {
        control.close()?;
    }
    let ready = ideas
        .iter()
        .filter(|idea| idea["status"] == "ready")
        .count();
    let status = if ready == 0 {
        "failed"
    } else if ready == opts.count {
        "complete"
    } else {
        "partial"
    };
    let report = json!({"version":1,"status":status,"brief":opts.brief,"agent":provider,
        "ready":ready,"count":opts.count,"ideas":ideas,"gallery":"index.html"});
    save(&root.join("ideas.json"), &report)?;
    gallery::write(&root, &report)?;
    let mut result = report;
    result["project"] = json!(root);
    if ready == 0 {
        return Err(Fault {
            code: "ideas_failed".into(),
            message: format!(
                "No prototypes built. Details are in {}",
                root.join("ideas.json").display()
            ),
            report: Some(result),
        });
    }
    Ok(result)
}
