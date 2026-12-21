//! Plan an editable keep-out and review it over the original articulated model.
mod viewer;
use super::{files, output_directory, parse_unique, save, Fault, Path};
use crate::mechanical_cli;
use feta::{
    inspect::import,
    motion::{editor, envelope},
};
use serde_json::{json, Value};
use std::fs;

const USAGE:&str="feta motion-envelope SOURCE.json|MODEL.glb PLAN.json --cell METRES [--margin METRES] [--part SELECTOR]... -o NEW_DIR";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({"usage":USAGE,"guide":"docs/motion-envelope.md",
            "selection":"Defaults to all joint-owned parts. Repeat --part to combine selectors.",
            "plan":"Literal hinge and slider plan. Checks are not run. Use animate to verify the motion.",
            "output":"Separate editable keep-out boxes, Standard GLB, volume report and offline review.",
            "scope":"Conservative estimate of the space visited over the whole clip. Larger cells use fewer boxes."}));
    }
    let [file, plan, flags @ .., o, out] = args else {
        return Err(USAGE.into());
    };
    if o != "-o" || flags.len() % 2 != 0 {
        return Err(USAGE.into());
    }
    let (mut cell, mut margin) = (None, None);
    let mut selectors = Vec::new();
    for pair in flags.chunks_exact(2) {
        match pair[0].as_str() {
            "--part" => selectors.push(pair[1].clone()),
            "--cell" if cell.is_none() => cell = Some(pair[1].parse::<f64>().map_err(|_| USAGE)?),
            "--margin" if margin.is_none() => {
                margin = Some(pair[1].parse::<f64>().map_err(|_| USAGE)?)
            }
            _ => return Err(USAGE.into()),
        }
    }
    let (cell, margin) = (cell.ok_or(USAGE)?, margin.unwrap_or(0.));
    let parts = (!selectors.is_empty()).then_some(selectors);
    let dest = Path::new(out);
    output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new envelope directory".into());
    }
    let raw = parse_unique(&files::input(plan)?)?;
    let (result, scene) = if file.to_ascii_lowercase().ends_with(".glb") {
        let source = import::glb(&mechanical_cli::read(file)?)?;
        let result = envelope::imported(&source, raw, cell, margin, parts)?;
        (result, editor::imported(source, None)?.scene)
    } else {
        let source = files::initial(file)?;
        let result = envelope::native(&source, raw, cell, margin, parts)?;
        (result, editor::native(&source, None)?.scene)
    };
    let mut project = json!({"blocks":result.blocks});
    project["scene"] = scene;
    project["plan"] = result.plan;
    project["report"] = result.report;
    let html = viewer::page(&project)?;
    let report = &project["report"];
    fs::create_dir(dest)?;
    save(
        &dest.join("scene.json"),
        &serde_json::to_vec_pretty(&result.scene)?,
    )?;
    save(&dest.join("model.glb"), &result.model)?;
    save(
        &dest.join("report.json"),
        &serde_json::to_vec_pretty(report)?,
    )?;
    save(
        &dest.join("motion.json"),
        &serde_json::to_vec(&project["plan"])?,
    )?;
    save(&dest.join("review.html"), &html)?;
    Ok(
        json!({"scene":dest.join("scene.json"),"path":dest.join("model.glb"),"report":dest.join("report.json"),
      "motion":dest.join("motion.json"),"review":dest.join("review.html"),
      "boxes":report["boxes"],"volume":report["volume"],"cells":report["cells"]}),
    )
}
