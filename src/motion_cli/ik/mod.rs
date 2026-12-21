//! Solve target positions, run the plan's checks and bake a replayable clip.
mod viewer;
use super::{files, output_directory, parse_unique, save, Bindings, Fault, Path};
use crate::mechanical_cli;
use feta::{
    inspect::import,
    motion::{self, editor, ik},
};
use serde_json::{json, Value};
use std::fs;

const USAGE: &str = "feta solve-motion SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({"usage":USAGE,"guide":"docs/inverse-kinematics.md",
            "request":"Literal plan, part, point in rest world metres, bounded joint IDs in controls, timed [seconds,x,y,z] targets, optional tolerance in metres and ease. To control orientation add one [x,y,z,w] quaternion per target in orientations, with angleTolerance in degrees.",
            "scope":"Tracks position and optional world rotation from rest at frame and key times. Use refine for additional playback checks. Include clearance checks in the plan for obstacles."}));
    }
    let [file, request, flags @ .., o, out] = args else {
        return Err(USAGE.into());
    };
    if o != "-o" || !(flags.is_empty() || flags == ["--review"]) {
        return Err(USAGE.into());
    }
    let dest = Path::new(out);
    output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new solve-motion directory".into());
    }
    let req = parse_unique(&files::input(request)?)?;
    let review = !flags.is_empty();
    let bindings = Bindings::new();
    let (solution, model, checks, scene) = if file.to_ascii_lowercase().ends_with(".glb") {
        let source = import::glb(&mechanical_cli::read(file)?)?;
        let solution = ik::imported(&source, req)?;
        let Some(plan) = &solution.motion else {
            return miss(dest, &solution.report);
        };
        let clip = motion::animate_glb(&source.base, &source.meshes, plan, &bindings, false)?;
        let scene = review.then(|| editor::imported(source, None)).transpose()?;
        (solution, clip.model, clip.report, scene)
    } else {
        let source = files::initial(file)?;
        let solution = ik::native(&source, req)?;
        let Some(plan) = &solution.motion else {
            return miss(dest, &solution.report);
        };
        let clip = motion::animate(&source, plan, &bindings, false, false)?;
        let scene = review.then(|| editor::native(&source, None)).transpose()?;
        (solution, clip.model, clip.report, scene)
    };
    let mut project = json!({});
    project["plan"] = solution.motion.unwrap();
    project["seed"] = solution.seed;
    project["report"] = solution.report;
    let html = if let Some(rest) = scene.filter(|_| model.is_some()) {
        project["scene"] = rest.scene;
        Some(viewer::page(&project)?)
    } else {
        None
    };
    fs::create_dir(dest)?;
    save(
        &dest.join("report.json"),
        &serde_json::to_vec_pretty(&project["report"])?,
    )?;
    save(
        &dest.join("checks.json"),
        &serde_json::to_vec_pretty(&checks)?,
    )?;
    let bytes = model.ok_or_else(|| format!("motion checks failed, see {out}/checks.json"))?;
    save(
        &dest.join("motion.json"),
        &serde_json::to_vec(&project["plan"])?,
    )?;
    let mut result = json!({"path":dest.join("model.glb"),"bytes":bytes.len(),
        "motion":dest.join("motion.json"),"report":dest.join("report.json"),
        "checks":dest.join("checks.json"),"maxError":project["report"]["maxError"],
        "sampleCount":project["report"]["sampleCount"]});
    if let Some(angle) = project["report"].get("maxAngleError") {
        result["maxAngleError"] = angle.clone();
    }
    if let Some(page) = html {
        let path = dest.join("review.html");
        save(&path, &page)?;
        result["review"] = json!(path);
    }
    save(&dest.join("model.glb"), &bytes)?;
    Ok(result)
}

fn miss(dest: &Path, report: &Value) -> Result<Value, Fault> {
    fs::create_dir(dest)?;
    let path = dest.join("report.json");
    save(&path, &serde_json::to_vec_pretty(report)?)?;
    Err(format!("target missed, see {}", path.display()).into())
}
