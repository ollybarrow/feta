//! Optional, isolated Open CASCADE bridge. Neither scene JSON nor an input
//! part name is interpreted as a script, command line, or filesystem path.
mod bundle;
mod edit;
mod engineer;
mod feature;
mod history;
mod kernel;
mod scene;
mod sketch;
pub(crate) mod tools;

pub use engineer::run as engineer_cli;
pub(crate) use kernel::probe;

use crate::{
    operations::{output_directory, read_scene, write_new, Fault, MAX_SCENE_BYTES},
    protocol::parse_unique,
    session::Session,
};
use bundle::{publish, rebuild, rebuild_history, scene_bytes, stage_rebuild, write_bundle};
use edit::Options;
use history::History;
use kernel::{build_job, decode, MAX_CAD_BYTES};
use scene::{build_scene, operations};
use serde_json::{json, Value};
use std::{fs, io::Read, path::Path};

const HELP: &str = "feta cad solve DESIGN.json [OPTIONS]
feta cad history DESIGN.json [OPTIONS]
feta cad engineer DESIGN.json PLAN.json -o NEW_DIR
feta cad edit DESIGN.json [OPTIONS] -o NEW.json
feta cad build DESIGN.json [OPTIONS] -o NEW.step|NEW.iges
feta cad rebuild DESIGN.json [OPTIONS] [--tolerance-mm N] -o NEW_DIR
OPTIONS: [--edits FILE.json] [--set NAME=NUMBER]... [--suppress ID|--enable ID]... [--through BODY]
Solve and history show solved sketch points, residuals and degrees of freedom offline. Rebuild emits the editable design,
measured history, STEP, Feta scene, Packed GLB and PNG. See docs/parametric-cad.md and docs/engineering-loop.md.
feta cad build SCENE.json [--plan OPS.json] -o NEW.step|NEW.iges
feta cad import MODEL.step|MODEL.iges [--tolerance-mm N] -o NEW.json
See docs/cad.md for Open CASCADE setup and scene operations.";

pub fn format(path: &str) -> Option<&'static str> {
    match Path::new(path)
        .extension()?
        .to_str()?
        .to_ascii_lowercase()
        .as_str()
    {
        "stp" | "step" => Some("step"),
        "igs" | "iges" => Some("iges"),
        _ => None,
    }
}

fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>, Fault> {
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut data)?;
    if data.is_empty() || data.len() as u64 > limit {
        return Err(format!("expected a nonempty file of at most {} MiB", limit >> 20).into());
    }
    Ok(data)
}

fn read_json(path: &str) -> Result<Value, Fault> {
    Ok(parse_unique(&bounded(Path::new(path), MAX_SCENE_BYTES)?)?)
}

fn check_tolerance(tolerance: f64) -> Result<(), Fault> {
    if !(0.00001..=1000.).contains(&tolerance) {
        return Err("CAD tolerance must be 0.00001 to 1000 mm".into());
    }
    Ok(())
}

pub fn import(input: &str, tolerance: f64) -> Result<Session, Fault> {
    check_tolerance(tolerance)?;
    let ext = format(input).ok_or(HELP)?;
    decode(&bounded(Path::new(input), MAX_CAD_BYTES)?, ext, tolerance)
}

fn build(input: &str, flags: &[String], ext: &str) -> Result<(Vec<u8>, Value), Fault> {
    let value = read_json(input)?;
    if value.get("features").is_some() {
        let mut history = History::new(value, Options::parse(flags, false)?)?;
        let bytes = history.build(ext)?;
        return Ok((bytes, history.report));
    }
    let plan = operations(match flags {
        [] => None,
        [f, p] if f == "--plan" => Some(read_json(p)?),
        _ => return Err(HELP.into()),
    })?;
    let scene = if value.get("scene").is_some() {
        crate::project::session(&serde_json::from_value(value)?)?.scene()
    } else {
        let mut session = Session::default();
        session.load(serde_json::from_value(value)?)?;
        session.scene()
    };
    build_scene(scene, plan, ext)
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["-h"] || args == ["--help"] {
        return Ok(json!({"usage":HELP}));
    }
    if let [action, input, flags @ ..] = args {
        if action == "engineer" {
            return engineer::run(&args[1..]);
        }
        if action == "history" || action == "solve" {
            return Ok(History::new(read_json(input)?, Options::parse(flags, false)?)?.report);
        }
    }
    let [action, input, flags @ .., flag, output] = args else {
        return Err(HELP.into());
    };
    let path = Path::new(output);
    if flag != "-o" {
        return Err(HELP.into());
    }
    output_directory(path)?;
    if path.try_exists()? {
        return Err("choose a new CAD output path".into());
    }
    let (bytes, mut result) = match action.as_str() {
        "rebuild" => return rebuild(input, flags, path),
        "edit" if output.ends_with(".json") => {
            let history = History::new(read_json(input)?, Options::parse(flags, false)?)?;
            (history.document()?, history.report)
        }
        "build" => build(input, flags, format(output).ok_or(HELP)?)?,
        "import" if output.ends_with(".json") => {
            let tolerance = match flags {
                [] => crate::reverse::DEFAULT_MM,
                [f, t] if f == "--tolerance-mm" => t.parse().map_err(|_| HELP)?,
                _ => return Err(HELP.into()),
            };
            let s = import(input, tolerance)?;
            let mut summary = s.summary();
            summary["tolerance_mm"] = json!(tolerance);
            (scene_bytes(&s, None)?, summary)
        }
        _ => return Err(HELP.into()),
    };
    write_new(path, &bytes, |_| Ok(()))?;
    result["bytes"] = json!(bytes.len());
    result["path"] = json!(output);
    Ok(result)
}
