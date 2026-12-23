//! A static view accepts surfaces. Only a completed removal plan unlocks playback.
use super::{sweep, template, MAX_PARTS};
use crate::{
    model::Scene,
    operations::{self, Fault},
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
}

pub(super) fn viewer(session: &Session, result: &Value) -> Result<String, Fault> {
    let scene = session.scene();
    let parts = session
        .meshes()
        .into_iter()
        .zip(&scene.parts)
        .map(|(mesh, part)| ViewerPart {
            name: &mesh.name,
            color: part.color.as_deref().unwrap_or("#aec7c9"),
            positions: &mesh.positions,
            indices: &mesh.indices,
        })
        .collect();
    let data = Viewer {
        source: &scene,
        name: &scene.name,
        parts,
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

const HELP: &str = "feta visualize SCENE.json [--checks CHECKS.json] -o NEW.html
Open a static model or snapshot in an offline 3D viewer. Select parts, preview colours
and save an edited scene. Use --checks to compare native and Packed surfaces against
a verify_surfaces checks array wrapped in a JSON object. For planned assembly playback use feta disassemble.";

pub fn visualize_cli(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage": HELP}));
    }
    let (file, checks, flag, dest) = match args {
        [file, flag, dest] => (file, None, flag, dest),
        [file, key, checks, flag, dest] if key == "--checks" => (file, Some(checks), flag, dest),
        _ => return Err(HELP.into()),
    };
    let path = Path::new(dest);
    if !matches!(flag.as_str(), "-o" | "--output") || path.extension().is_none_or(|v| v != "html") {
        return Err(HELP.into());
    }
    let session = operations::read_scene(Path::new(file))?;
    let meshes = session.meshes();
    let triangles = meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>();
    if !(1..=MAX_PARTS).contains(&meshes.len()) || triangles > sweep::MAX_TRIANGLES {
        return Err("visualize expects 1–120 parts and at most 400000 triangles".into());
    }
    let mut data = json!({"steps":[], "blocked":[]});
    if let Some(plan) = checks {
        data["verification"] = operations::verify_surfaces::for_viewer(&session, Path::new(plan))?;
    }
    let html = viewer(&session, &data)?;
    operations::write_new(path, html.as_bytes(), |_| Ok(()))?;
    let mut result =
        json!({"path":dest, "parts":meshes.len(), "triangles":triangles, "bytes":html.len()});
    if checks.is_some() {
        result["verification"] = data["verification"].take();
    }
    Ok(result)
}
