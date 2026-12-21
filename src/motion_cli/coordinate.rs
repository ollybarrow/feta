//! Publish a checked schedule. The simultaneous start is for comparison only.
use super::{editor, files, output_directory, parse_unique, save, Bindings, Fault, Path};
use crate::mechanical_cli;
use feta::{
    inspect::import,
    motion::{self, review, route::coordinate},
    project::MAX_PROJECT_INPUT,
};
use serde_json::{json, Value};
use std::fs;

const USAGE: &str =
    "feta coordinate-motion SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({
            "usage":USAGE, "guide":"docs/motion-coordination.md",
            "request":{"payloads":[
                {"id":"Amber","parts":["Amber *"],"waypoints":[{"offset":[0.64,0,0],"frames":36}]},
                {"id":"Teal","parts":["Teal *"],"waypoints":[{"offset":[0,0,0.64],"frames":36}]}
            ],"clearance":0.008,"fps":12,"probe":0.05},
            "units":"XYZ offsets from rest and gaps in metres, travel frames per leg",
            "rampGuide":"docs/motion-ramps.md",
            "limits":"For automatic timing from rest to rest, set speed and acceleration for translation (m/s and m/s²), angularSpeed and angularAcceleration for rotation (degrees/s and degrees/s²). Frames become optional minima. Limited payloads can wait at the start or a waypoint.",
            "limitedPayload":{"id":"Amber","parts":["Amber *"],"limits":{"speed":0.6,"acceleration":0.9},
                "waypoints":[{"offset":[0.64,0,0]}]},
            "rotation":"Add turn to a payload and angle in signed degrees from rest to every waypoint. At most 90 degrees per frame. The pivot moves with the offset.",
            "turningPayload":{"id":"Ruby","parts":["Ruby *"],"turn":{"pivot":[-0.225,0,0],"axis":[0,1,0]},
                "waypoints":[{"offset":[0,0,0],"angle":90,"frames":12},{"offset":[0,0,0],"angle":180,"frames":12}]},
            "review":"Compare Together and Scheduled at sampled poses. Check baselineConflicts for swept conflicts between samples."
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
        return Err("choose a new schedule output directory".into());
    }
    let req = parse_unique(&files::input(request)?)?;
    let compare = !flags.is_empty();
    let bindings = Bindings::new();
    let (proposal, model, report, mut project) = if file.to_ascii_lowercase().ends_with(".glb") {
        let input = import::glb(&mechanical_cli::read(file)?)?;
        let plan = coordinate::imported(&input, &req)?;
        let clip = motion::animate_glb(&input.base, &input.meshes, &plan.motion, &bindings, false)?;
        let project = compare
            .then(|| review::imported_project(input, &plan.baseline, Some(&plan.motion), 1))
            .transpose()?;
        (plan, clip.model, clip.report, project)
    } else {
        let input = files::initial(file)?;
        let plan = coordinate::native(&input, &req)?;
        let clip = motion::animate(&input, &plan.motion, &bindings, false, false)?;
        let project = compare
            .then(|| review::native_project(&input, &plan.baseline, Some(&plan.motion), 1))
            .transpose()?;
        (plan, clip.model, clip.report, project)
    };
    if let Some(data) = project.as_mut() {
        data["review"]["schedule"] = proposal.report.clone();
    }
    let page = project.as_ref().map(editor::page).transpose()?;
    let baseline = serde_json::to_vec(&proposal.baseline)?;
    let motion = serde_json::to_vec(&proposal.motion)?;
    if baseline.len().max(motion.len()) as u64 > MAX_PROJECT_INPUT {
        return Err("coordination plan exceeds the 16 MiB replay limit".into());
    }
    let schedule = &proposal.report;
    fs::create_dir(dest)?;
    save(
        &dest.join("schedule.json"),
        &serde_json::to_vec_pretty(schedule)?,
    )?;
    save(
        &dest.join("report.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    let bytes = model.ok_or_else(|| format!("motion checks failed, see {out}/report.json"))?;
    save(&dest.join("motion.json"), &motion)?;
    save(&dest.join("baseline.json"), &baseline)?;
    let mut result = json!({
        "path":dest.join("model.glb"),"bytes":bytes.len(),
        "schedule":dest.join("schedule.json"),"report":dest.join("report.json"),
        "motion":dest.join("motion.json"),"baseline":dest.join("baseline.json"),
        "frames":schedule["frames"],"nominalFrames":schedule["nominalFrames"],
        "delayFrames":schedule["delayFrames"],"baselineConflicts":schedule["baselineConflicts"]
    });
    if let Some(html) = page {
        let path = dest.join("review.html");
        save(&path, html.as_bytes())?;
        result["review"] = json!(path);
    }
    save(&dest.join("model.glb"), &bytes)?;
    Ok(result)
}
