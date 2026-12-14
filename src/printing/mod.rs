//! Offline print preparation. Geometry checks, packing, estimates, interchange
//! formats and the layer viewer require no external application.
mod estimate;
mod gcode;
mod layers;
mod layout;
mod resin;
mod settings;
mod slicer;
pub mod three_mf;

use crate::{
    exchange::Format,
    manufacture,
    model::{
        math::{cross, sub},
        Mesh,
    },
    operations::{output_directory, write_new, Fault},
};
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

/// Print coordinates are lower-left, in millimetres, Z up. Convert specifically
/// for STL. The standard 3MF writer performs this conversion itself.
fn stl(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let rotated: Vec<_> = meshes
        .iter()
        .map(|mesh| Mesh {
            name: mesh.name.clone(),
            positions: mesh.positions.iter().map(|&[x, y, z]| [x, -z, y]).collect(),
            indices: mesh.indices.clone(),
            ..Mesh::default()
        })
        .collect();
    let mut bytes = Format::Stl.encode(&rotated.iter().collect::<Vec<_>>())?;
    bytes[..80].fill(0);
    let header = b"Feta print plate, millimetres, Z up";
    bytes[..header.len()].copy_from_slice(header);
    Ok(bytes)
}

fn validate(meshes: &[&Mesh]) -> Result<(), Fault> {
    crate::exchange::check_size(meshes)?;
    if meshes.is_empty()
        || meshes.len() > 512
        || meshes.iter().map(|m| m.positions.len()).sum::<usize>() > 1_000_000
    {
        return Err("print job needs 1..512 parts and at most one million vertices".into());
    }
    let mut names = std::collections::HashSet::new();
    for m in meshes {
        if !crate::model::valid_name(&m.name) || !names.insert(&m.name) {
            return Err("print input requires distinct, valid part names".into());
        }
        if m.indices.is_empty()
            || !m.indices.len().is_multiple_of(3)
            || m.indices.iter().any(|&i| i as usize >= m.positions.len())
            || m.positions.iter().flatten().any(|x| !x.is_finite())
        {
            return Err(format!("invalid mesh {:?}", m.name).into());
        }
        for f in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = f.map(|i| m.positions[i as usize].map(f64::from));
            if cross(sub(b, a), sub(c, a)) == [0.; 3] {
                return Err(format!("collapsed print triangle in {:?}", m.name).into());
            }
        }
    }
    Ok(())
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
    validate(&selected)?;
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
    validate(&plate)?;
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
    fs::write(folder.join("plate.stl"), stl(&plate)?)?;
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
pub fn inspect(input: &Path, settings: &Settings, view: Option<&Path>) -> Result<Value, Fault> {
    settings.validate()?;
    let data = bounded(input)?;
    let ext = input
        .extension()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (mut report, html) = match ext.as_str() {
        "sl1" | "sl1s" if settings.process != "resin" => {
            return Err("SL1 inspection requires a resin profile".into())
        }
        "gcode" | "gco" | "g" if settings.process != "fdm" => {
            return Err("G-code inspection requires an FDM profile".into())
        }
        "gcode" | "gco" | "g" => (
            gcode::analyze(
                &data,
                settings.bed_mm,
                settings.filament_mm,
                settings.density,
                settings.price_kg,
            )?,
            view.map(|_| gcode::preview(&data, settings.bed_mm))
                .transpose()?,
        ),
        "sl1" | "sl1s" => resin::inspect(&data, settings, view.is_some())?,
        _ => return Err("inspect expects plain text .gcode, .gco, .g or a .sl1 archive".into()),
    };
    if let (Some(path), Some(html)) = (view, html) {
        if path.extension().and_then(|v| v.to_str()) != Some("html") {
            return Err("preview output must end in .html".into());
        }
        write_new(path, html.as_bytes(), |_| Ok(()))?;
        report["preview"] = json!(path);
    }
    Ok(report)
}
