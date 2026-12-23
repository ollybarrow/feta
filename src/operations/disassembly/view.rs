//! A static view accepts surfaces. Only a completed removal plan unlocks playback.
use super::{sweep, template, MAX_PARTS};
use crate::{
    model::Scene,
    operations::{self, Fault},
    project::{self, Snapshot},
    session::Session,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;

#[derive(Serialize)]
struct ViewerPart<'a> {
    name: &'a str,
    color: &'a str,
    positions: &'a [[f32; 3]],
    indices: &'a [u32],
}
#[derive(Serialize)]
struct Comparison<'a> {
    #[serde(flatten)]
    report: &'a Value,
    parts: Vec<ViewerPart<'a>>,
}

#[derive(Serialize)]
struct Viewer<'a> {
    source: &'a Scene,
    name: &'a str,
    parts: Vec<ViewerPart<'a>>,
    steps: &'a Value,
    pass: &'a Value,
    blocked: &'a Value,
    anchor: &'a Value,
    mount: &'a Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    verification: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparison: Option<Comparison<'a>>,
}

pub(super) fn viewer(session: &Session, result: &Value) -> Result<String, Fault> {
    render(session, &session.scene(), result, None)
}

fn parts<'a>(session: &'a Session, scene: &'a Scene) -> Vec<ViewerPart<'a>> {
    session
        .meshes()
        .into_iter()
        .zip(&scene.parts)
        .map(|(mesh, part)| ViewerPart {
            name: &mesh.name,
            color: part.color.as_deref().unwrap_or("#aec7c9"),
            positions: &mesh.positions,
            indices: &mesh.indices,
        })
        .collect()
}

fn render(
    session: &Session,
    scene: &Scene,
    result: &Value,
    comparison: Option<Comparison<'_>>,
) -> Result<String, Fault> {
    let data = Viewer {
        source: scene,
        name: &scene.name,
        parts: parts(session, scene),
        comparison,
        steps: &result["steps"],
        pass: &result["pass"],
        blocked: &result["blocked"],
        anchor: &result["anchor"],
        mount: &result["mount"],
        verification: result.get("verification"),
    };
    let safe = serde_json::to_string(&data)?.replace('<', "\\u003c");
    Ok(template::HTML.replacen("__FETA_EXPLOSION__", &safe, 1))
}

struct Model {
    session: Session,
    snapshot: Snapshot,
    triangles: usize,
}

fn read_model(path: &Path) -> Result<Model, Fault> {
    let session = operations::read_scene(path)?;
    let meshes = session.meshes();
    let triangles = meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>();
    if !(1..=MAX_PARTS).contains(&meshes.len()) || triangles > sweep::MAX_TRIANGLES {
        return Err("visualize expects 1–120 parts and at most 400000 triangles".into());
    }
    let snapshot = operations::plans::snapshot(&session, None)?;
    Ok(Model {
        session,
        snapshot,
        triangles,
    })
}

const HELP: &str =
    "feta visualize SCENE.json [--compare BEFORE.json] [--checks CHECKS.json] -o NEW.html
Open a static model or snapshot in an offline 3D viewer. Select parts, preview colours
and save the current scene. Use --compare to review changes by part name. Use --checks
with a verify_surfaces checks array wrapped in a JSON object. Each checked part must
exist in both scenes when comparing. For planned assembly playback use feta disassemble.";

pub fn visualize_cli(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage": HELP}));
    }
    let [file, options @ .., flag, dest] = args else {
        return Err(HELP.into());
    };
    let path = Path::new(dest);
    if !matches!(flag.as_str(), "-o" | "--output") || path.extension().is_none_or(|v| v != "html") {
        return Err(HELP.into());
    }
    let (mut compare, mut checks) = (None, None);
    for pair in options.chunks(2) {
        match pair {
            [key, value] if key == "--compare" && compare.is_none() => {
                compare = Some(Path::new(value))
            }
            [key, value] if key == "--checks" && checks.is_none() => {
                checks = Some(Path::new(value))
            }
            _ => return Err(HELP.into()),
        }
    }
    let current = read_model(Path::new(file))?;
    let before = compare.map(read_model).transpose()?;
    let mut data = json!({"steps":[], "blocked":[]});
    if let Some(old) = &before {
        let mut report = project::diff(&old.snapshot, &current.snapshot);
        // The viewer compares normalized scenes, without snapshot group metadata.
        report.as_object_mut().unwrap().remove("groups");
        report["name"] = json!(old.snapshot.scene.name);
        data["comparison"] = report;
    }
    if let Some(plan) = checks {
        let (verification, previous) = operations::verify_surfaces::for_viewer(
            &current.session,
            before.as_ref().map(|old| &old.session),
            plan,
        )?;
        data["verification"] = verification;
        if let Some(previous) = previous {
            data["comparison"]["beforeVerification"] = previous;
        }
    }
    let comparison = before.as_ref().map(|old| Comparison {
        report: &data["comparison"],
        parts: parts(&old.session, &old.snapshot.scene),
    });
    let scene = &current.snapshot.scene;
    let html = render(&current.session, scene, &data, comparison)?;
    operations::write_new(path, html.as_bytes(), |_| Ok(()))?;
    let mut result = json!({"path":dest, "parts":scene.parts.len(),
        "triangles":current.triangles, "bytes":html.len()});
    for key in ["verification", "comparison"] {
        if let Some(value) = data.get_mut(key) {
            result[key] = value.take();
        }
    }
    Ok(result)
}
