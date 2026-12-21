//! Compare an authored joint move with the checked path around obstacles.
use super::{editor, files, output_directory, parse_unique, save, Bindings, Fault, Path};
use crate::mechanical_cli;
use feta::{
    inspect::import,
    motion::{self, joint_path, review},
    project::MAX_PROJECT_INPUT,
};
use serde_json::{json, Value};
use std::fs;

const USAGE: &str = "feta route-joints SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({
            "usage":USAGE, "guide":"docs/joint-paths.md",
            "request":"Literal hinge and slider plan with clearance checks and 1 to 12 bounded joint IDs in controls. Other joints must be driven or constant. Optional ease (linear or smooth), iterations (1 to 4096, default 512 per leg) and substeps (1 to 16, default 4).",
            "scope":"By default preserve the joint poses at control key times. Only specified clearance pairs are checked.",
            "goals":"Optional object with part (exact name), point (rest world XYZ in metres) and 2 to 256 increasing targets [seconds,x,y,z] in world metres from zero to duration. Control keys become guesses. Feta routes freely between goals. Set tolerance in metres (default 0.001). For orientation at each goal add orientations as [x,y,z,w] rotations from rest and optional angleTolerance in degrees (default 0.5).",
            "timing":"Optional object. In timing.limits give each control and optionally its driven followers a speed and acceleration by joint ID (degrees/s and degrees/s² for hinges, m/s and m/s² for sliders). Omit ease or use smooth. Use timing.mode fixed (default) to keep stop times or report timing_failed. Use stretch to extend short legs and shift later stops. See docs/joint-timing.md.",
            "review":"Compare the seed and routed plans offline. For solved goals the seed moves directly between the solved joint poses. Inspect report.goals for target errors and report.timing for planned peaks. GLB playback interpolates frame samples."
        }));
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
        return Err("choose a new route-joints directory".into());
    }
    let req = parse_unique(&files::input(request)?)?;
    let compare = !flags.is_empty();
    let bindings = Bindings::new();
    let (route, clip, mut project) = if file.to_ascii_lowercase().ends_with(".glb") {
        let input = import::glb(&mechanical_cli::read(file)?)?;
        let route = joint_path::imported(&input, req)?;
        let plan = route.motion.as_ref();
        let clip = plan
            .map(|p| motion::animate_glb(&input.base, &input.meshes, p, &bindings, false))
            .transpose()?
            .map(|out| (out.model, out.report));
        let project = compare
            .then(|| review::imported_project(input, &route.seed, plan, route.substeps))
            .transpose()?;
        (route, clip, project)
    } else {
        let input = files::initial(file)?;
        let route = joint_path::native(&input, req)?;
        let plan = route.motion.as_ref();
        let clip = plan
            .map(|p| motion::animate(&input, p, &bindings, false, false))
            .transpose()?
            .map(|out| (out.model, out.report));
        let project = compare
            .then(|| review::native_project(&input, &route.seed, plan, route.substeps))
            .transpose()?;
        (route, clip, project)
    };
    if let (Some(page), Some(_)) = (&mut project, &route.motion) {
        for key in ["goals", "timing"] {
            if let Some(data) = route.report.get(key) {
                page["review"][key] = data.clone();
            }
        }
    }
    let page = project.as_ref().map(editor::page).transpose()?;
    let seed = serde_json::to_vec(&route.seed)?;
    let motion = route.motion.as_ref().map(serde_json::to_vec).transpose()?;
    if seed.len().max(motion.as_ref().map_or(0, Vec::len)) as u64 > MAX_PROJECT_INPUT {
        return Err("joint plan exceeds the 16 MiB replay limit".into());
    }
    fs::create_dir(dest)?;
    save(&dest.join("seed.json"), &seed)?;
    save(
        &dest.join("report.json"),
        &serde_json::to_vec_pretty(&route.report)?,
    )?;
    let mut result = json!({
        "seed":dest.join("seed.json"), "report":dest.join("report.json"),
        "status":route.report["status"], "substeps":route.substeps
    });
    if let Some(html) = page {
        let path = dest.join("review.html");
        save(&path, html.as_bytes())?;
        result["review"] = json!(path);
    }
    let (Some((model, checks)), Some(plan)) = (clip, motion) else {
        return Err(format!("joint routing failed, see {out}/report.json").into());
    };
    save(
        &dest.join("checks.json"),
        &serde_json::to_vec_pretty(&checks)?,
    )?;
    let bytes = model.ok_or_else(|| format!("motion checks failed, see {out}/checks.json"))?;
    save(&dest.join("motion.json"), &plan)?;
    save(&dest.join("model.glb"), &bytes)?;
    result["motion"] = json!(dest.join("motion.json"));
    result["checks"] = json!(dest.join("checks.json"));
    result["path"] = json!(dest.join("model.glb"));
    result["bytes"] = json!(bytes.len());
    Ok(result)
}
