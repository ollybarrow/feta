//! One independent agent call per editable concept. The parent builds every artifact.
mod gallery;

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

const USAGE: &str = r#"feta ideas BRIEF [-o NEW_DIR] [--count 2..4]
    [--agent codex|claude | --agent-command PATH] [--model NAME] [--max-seconds N]
feta ideas BRIEF --collect DIR [-o NEW_DIR] [--count 2..4]

Run independent agents in parallel for rough 3D concepts. Defaults to three
agents, 180 seconds shared across calls and a new out/ideas-* directory.
Use --collect to build numbered replies (01.json, 02.json, ...) from chat
agents without starting more processes. Open index.html to compare drafts.
Aliases: /ideas and */ideas. See docs/ideas.md."#;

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

enum Source {
    Agents(Agent, u64),
    Replies(PathBuf),
}

struct Options<'a> {
    brief: &'a str,
    count: usize,
    output: Option<&'a Path>,
    source: Source,
}

impl<'a> Options<'a> {
    fn parse(args: &'a [String]) -> Result<Self, Fault> {
        let (brief, flags) = args.split_first().ok_or(USAGE)?;
        if brief.trim().is_empty() || brief.starts_with('-') {
            return Err(USAGE.into());
        }
        let (mut output, mut count, mut seconds, mut collect) = (None, None, None, None);
        let (mut provider, mut model, mut command) = (None, None, None);
        let mut flags = flags.iter();
        while let Some(flag) = flags.next() {
            let value = flags
                .next()
                .filter(|v| !v.trim().is_empty())
                .ok_or(USAGE)?
                .as_str();
            match flag.as_str() {
                "-o" if output.is_none() => output = Some(Path::new(value)),
                "--count" if count.is_none() => {
                    count = Some(
                        value
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (2..=4).contains(n))
                            .ok_or("--count expects 2, 3 or 4 prototypes")?,
                    );
                }
                "--max-seconds" if seconds.is_none() => {
                    seconds = Some(
                        value
                            .parse::<u64>()
                            .ok()
                            .filter(|&n| {
                                n > 0
                                    && Instant::now().checked_add(Duration::from_secs(n)).is_some()
                            })
                            .ok_or("--max-seconds expects a positive time budget")?,
                    );
                }
                "--agent" if provider.is_none() => provider = Some(value),
                "--agent-command" if command.is_none() => command = Some(value),
                "--model" if model.is_none() => model = Some(value),
                "--collect" if collect.is_none() => collect = Some(PathBuf::from(value)),
                _ => return Err(USAGE.into()),
            }
        }
        let source = if let Some(dir) = collect {
            if provider.is_some() || command.is_some() || model.is_some() || seconds.is_some() {
                return Err("--collect cannot be combined with agent options".into());
            }
            if !dir.is_dir() {
                return Err("expected an existing directory of numbered replies".into());
            }
            Source::Replies(dir)
        } else {
            Source::Agents(
                Agent::resolve(provider, model, command)?,
                seconds.unwrap_or(180),
            )
        };
        Ok(Self {
            brief,
            count: count.unwrap_or(3),
            output,
            source,
        })
    }
}

fn reserve(output: Option<&Path>) -> Result<PathBuf, Fault> {
    if let Some(path) = output {
        let dest = std::env::current_dir()?.join(path);
        fs::create_dir_all(dest.parent().ok_or("choose a new ideas directory")?)?;
        fs::create_dir(&dest)
            .map_err(|e| format!("could not create new directory {}: {e}", dest.display()))?;
        Ok(dest.canonicalize()?)
    } else {
        fs::create_dir_all("out")?;
        Ok(tempfile::Builder::new()
            .prefix("ideas-")
            .tempdir_in("out")?
            .keep()
            .canonicalize()?)
    }
}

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
