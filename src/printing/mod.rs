//! Offline print preparation. Geometry checks, packing, estimates, interchange
//! formats and the layer viewer require no external application.
mod estimate;
mod firmware;
mod gcode;
mod inspection;
mod layers;
mod layout;
mod plate;
mod resin;
mod settings;
mod slicer;
pub mod three_mf;

use crate::{
    manufacture,
    model::Mesh,
    operations::{output_directory, Fault},
};
pub use inspection::inspect;
pub(crate) use layout::{first::FirstLayer, plates::arrange_set};
use serde_json::{json, Value};
pub use settings::{profiles, Settings};
use std::{fs, io::Read, path::Path};

pub(crate) fn session(
    s: &crate::session::Session,
    settings: Value,
    dest: Option<String>,
) -> Result<Value, Fault> {
    let opts = Settings::resolve(settings)?;
    let mut result = run(&s.meshes(), &opts, dest.as_deref().map(Path::new), false)?;
    result["revision"] = json!(s.revision);
    Ok(result)
}

/// With no destination, run a read-only quote. Slicing is restricted to
/// explicit local CLI invocations, never triggered by the JSON API.
pub fn run(
    meshes: &[&Mesh],
    options: &Settings,
    destination: Option<&Path>,
    slice: bool,
) -> Result<Value, Fault> {
    options.validate()?;
    if slice && destination.is_none() {
        return Err("slicing requires a new directory".into());
    }
    let parent = destination.map(output_directory).transpose()?;
    if let Some(dir) = destination {
        if dir.try_exists()? {
            return Err("choose a new print directory".into());
        }
    }
    let mut selected = meshes.to_vec();
    for part in &options.parts {
        if !selected.iter().any(|m| m.name == *part) {
            return Err(format!("unknown part {part:?}").into());
        }
    }
    if !options.parts.is_empty() {
        selected.retain(|m| options.parts.contains(&m.name));
    }
    plate::validate(&selected)?;
    let mut changes = vec![];
    let mut fixed = vec![];
    if options.repair {
        for mesh in selected.drain(..) {
            let mut copy = mesh.clone();
            changes.push(manufacture::repair_mesh(&mut copy)?);
            fixed.push(copy);
        }
    }
    let source = if options.repair {
        fixed.iter().collect()
    } else {
        selected
    };
    let (placed, layout) = layout::arrange(&source, options)?;
    let plate: Vec<_> = placed.iter().collect();
    plate::validate(&plate)?;
    let checks = manufacture::inspect_meshes(&plate, options.wall_mm, options.overhang_deg)?;
    let parts = checks["parts"].as_array().unwrap();
    let valid = parts.iter().all(|p| {
        p["watertight"] == true && p["orientation_ok"] == true && p["zero_volume_shells"] == 0
    });
    let estimate = estimate::estimate(&plate, options, valid);
    let mut warnings = vec![];
    if !valid {
        warnings.push(
            "Open, inverted or non-manifold geometry. Inspect checks and try repair on a copy."
                .to_owned(),
        );
    }
    if checks["pass"] != true {
        warnings
            .push("Review the manufacturing findings for each part before printing.".to_owned());
    }
    if estimate["overlapping_bounds_pairs"] != 0 {
        warnings.push("Some part bounds overlap. Check for intersections. The estimate adds part volumes independently.".to_owned());
    }
    if layout["placements"].as_array().is_some_and(|p| {
        p.iter()
            .any(|x| x["contact_mm2"].as_f64().unwrap_or(0.) <= 1e-8)
    }) {
        warnings
            .push("A placement has no flat contact area. Reorient it or add supports.".to_owned());
    }
    if options.process == "resin" {
        warnings
            .push("Inspect islands, drainage and trapped volumes in a resin slicer.".to_owned());
    }
    let mut report = json!({"profile":options.profile(),"layout":layout,"checks":checks,"estimate":estimate,"repairs":changes,
        "geometry_ok":valid,"sliced":false,"warnings":warnings});
    let (Some(dest), Some(parent)) = (destination, parent) else {
        return Ok(report);
    };
    if slice && !valid {
        return Err(Fault{code:"invalid_geometry".into(),message:"Slicing needs closed, consistently oriented volumes. Check the report or try --repair.".into(),report:Some(report)});
    }
    let tmp = tempfile::Builder::new()
        .prefix(".feta-print-")
        .tempdir_in(parent)?;
    let folder = tmp.path();
    fs::write(
        folder.join("profile.json"),
        serde_json::to_vec_pretty(&report["profile"])?,
    )?;
    fs::write(folder.join("settings.ini"), slicer::config(options))?;
    fs::write(folder.join("plate.stl"), plate::stl(&plate)?)?;
    let group_size = if options.separate { 1 } else { source.len() };
    match crate::exchange::plate_3mf(&plate, group_size) {
        Ok(bytes) => fs::write(folder.join("plate.3mf"), bytes)?,
        Err(reason) if !valid => report["warnings"]
            .as_array_mut()
            .unwrap()
            .push(json!(format!("3MF omitted: {reason}"))),
        Err(reason) => return Err(reason.into()),
    }
    let (view, summary) = layers::preview(&plate, options)?;
    fs::write(folder.join("layers.html"), view)?;
    report["preview"] = summary;
    if slice {
        let layers = report["preview"]["layers"].as_u64().unwrap();
        report["slice"] = slicer::slice(folder, options, layers)?;
        report["sliced"] = json!(true);
        report["warnings"].as_array_mut().unwrap().push(json!("Generic sliced file for review. Verify machine, firmware, material and toolpaths in your printer's slicer before use."));
    }
    let mut files = vec![];
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        files.push(entry.file_name().to_string_lossy().into_owned());
    }
    files.push("report.json".to_owned());
    files.sort();
    report["files"] = json!(files);
    fs::write(
        folder.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    if dest.try_exists()? {
        return Err("print output appeared during preparation".into());
    }
    fs::rename(folder, dest)?;
    Ok(
        json!({"dir":dest,"files":report["files"],"estimate":estimate,"geometry_ok":valid,"checks_pass":checks["pass"],
        "warnings":report["warnings"],"sliced":slice,"slice":report["slice"]}),
    )
}

pub(super) const LIMIT: u64 = 128 << 20;
fn bounded(path: &Path) -> Result<Vec<u8>, Fault> {
    let mut data = vec![];
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    if data.is_empty() || data.len() as u64 > LIMIT {
        return Err("expected a nonempty sliced file up to 128 MiB".into());
    }
    Ok(data)
}
