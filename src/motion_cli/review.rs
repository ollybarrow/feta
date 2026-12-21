//! Compare sampled motion plans. Clearance failures are reviewable results.
use super::{editor, files, output_directory, parse_unique, save, Fault, Path};
use crate::mechanical_cli;
use feta::{inspect::import, motion::review};
use serde_json::{json, Value};
use std::fs;

const USAGE:&str="feta review-motion SOURCE.json|MODEL.glb PLAN.json [--compare OTHER.json] [--substeps 1..16] -o NEW_DIR";

pub(super) fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] {
        return Ok(json!({"usage":USAGE,"guide":"docs/motion-review.md",
            "scope":"Sampled surface clearance only. Use animate to validate and export."}));
    }
    let [file, plan, flags @ .., o, out] = args else {
        return Err(USAGE.into());
    };
    if o != "-o" || flags.len() % 2 != 0 {
        return Err(USAGE.into());
    }
    let dest = Path::new(out);
    output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new review directory".into());
    }
    let (mut other, mut steps) = (None, None);
    for pair in flags.chunks_exact(2) {
        match pair[0].as_str() {
            "--compare" if other.is_none() => other = Some(parse_unique(&files::input(&pair[1])?)?),
            "--substeps" if steps.is_none() => {
                steps = Some(pair[1].parse::<usize>().map_err(|_| USAGE)?)
            }
            _ => return Err(USAGE.into()),
        }
    }
    let spec = parse_unique(&files::input(plan)?)?;
    let steps = steps.unwrap_or(1);
    let project = if file.to_ascii_lowercase().ends_with(".glb") {
        let source = import::glb(&mechanical_cli::read(file)?)?;
        review::imported_project(source, &spec, other.as_ref(), steps)?
    } else {
        review::native_project(&files::initial(file)?, &spec, other.as_ref(), steps)?
    };
    let html = editor::page(&project)?;
    let report = &project["review"]["report"];
    let mut result = json!({"review":dest.join("review.html"),"report":dest.join("report.json"),
        "motion":dest.join("motion.json"),"sampleCount":report["sampleCount"],"clearancePass":report["clearancePass"]});
    fs::create_dir(dest)?;
    let write = |name: &str, data: &Value| save(&dest.join(name), &serde_json::to_vec(data)?);
    write("motion.json", &project["plan"])?;
    write("report.json", report)?;
    if let Some(alt) = project["review"].get("alternative") {
        write("alternative.json", &alt["plan"])?;
        write("comparison.json", &alt["report"])?;
        result["alternative"] = json!(dest.join("alternative.json"));
        result["comparison"] = json!(dest.join("comparison.json"));
        result["comparisonPass"] = alt["report"]["clearancePass"].clone();
    }
    save(&dest.join("review.html"), html.as_bytes())?;
    Ok(result)
}
