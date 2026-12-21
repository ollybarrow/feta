//! Bake only an accepted path. All in-memory validation precedes publication.
use super::{editor, files, output_directory, parse_unique, save, Bindings, Fault, Path};
use crate::mechanical_cli;
use feta::{
    inspect::import,
    motion::{self, editor as project, route},
};
use serde_json::{json, Value};
use std::fs;

pub(super) const USAGE: &str =
    "feta route-motion SOURCE.json|MODEL.glb REQUEST.json [--editor] -o NEW_DIR";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({"usage":USAGE,"guide":"docs/motion-paths.md",
            "request":{"parts":["carriage"],"waypoints":[[0.4,0,0]],"clearance":0.002},
            "turnRequest":{"parts":["carriage"],"waypoints":[[0.4,0,0]],"clearance":0.002,
                "turn":{"axis":[0,1,0],"pivot":[0,0,0],"angles":[90],"atWaypoints":[0]}},
            "units":"offsets, pivot and clearance in metres, angles in degrees, duration in seconds"}));
    }
    let [file, request, flags @ .., o, out] = args else {
        return Err(USAGE.into());
    };
    if o != "-o" || !(flags.is_empty() || flags == ["--editor"]) {
        return Err(USAGE.into());
    }
    let dest = Path::new(out);
    output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new route output directory".into());
    }
    let req = parse_unique(&files::input(request)?)?;
    let page = !flags.is_empty();
    let bindings = Bindings::new();
    let (proposal, model, report, project) = if file.to_ascii_lowercase().ends_with(".glb") {
        let input = import::glb(&mechanical_cli::read(file)?)?;
        let route = route::imported(&input, &req)?;
        let clip =
            motion::animate_glb(&input.base, &input.meshes, &route.motion, &bindings, false)?;
        let project = page
            .then(|| project::imported(input, Some(route.motion.clone())))
            .transpose()?;
        (route, clip.model, clip.report, project)
    } else {
        let input = files::initial(file)?;
        let route = route::native(&input, &req)?;
        let clip = motion::animate(&input, &route.motion, &bindings, false, false)?;
        let project = page
            .then(|| project::native(&input, Some(route.motion.clone())))
            .transpose()?;
        (route, clip.model, clip.report, project)
    };
    let html = project.as_ref().map(editor::page).transpose()?;
    fs::create_dir(dest)?;
    let write = |name: &str, value: &Value| -> Result<(), Fault> {
        save(&dest.join(name), &serde_json::to_vec_pretty(value)?)
    };
    write("report.json", &report)?;
    write("route.json", &proposal.report)?;
    let bytes = model.ok_or_else(|| format!("motion checks failed, see {out}/report.json"))?;
    write("motion.json", &proposal.motion)?;
    let mut result = json!({"path":dest.join("model.glb"),"bytes":bytes.len(),
        "motion":dest.join("motion.json"),"report":dest.join("report.json"),
        "route":dest.join("route.json"),"length":proposal.report["length"],
        "direct":proposal.report["direct"]});
    if let Some(html) = html {
        let path = dest.join("editor.html");
        save(&path, html.as_bytes())?;
        result["editor"] = json!(path);
    }
    save(&dest.join("model.glb"), &bytes)?;
    Ok(result)
}
