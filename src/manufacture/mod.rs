//! Per-part printability screening of an editable scene.
mod measure;
mod repair;
pub(crate) mod topology;

use crate::{
    operations::{read_scene, write_new, Fault, MAX_SCENE_BYTES},
    session::Session,
};
use serde_json::{json, Value};
use std::path::Path;
use topology::Geometry;

pub const HELP: &str =
    "feta manufacture SCENE.json [--wall-mm N] [--overhang-deg N] [--repair NEW.json]
Check each part for watertightness, winding, sampled wall thickness (default 0.8 mm)
and downward overhangs (default 45 degrees from vertical, Y up). Inspect pass and
issues in the JSON report. --repair writes a new scene with conservative mesh edits.";

struct Options<'a> {
    wall: f64,
    angle: f64,
    repair: Option<&'a Path>,
}

fn options(args: &[String]) -> Result<Options<'_>, Fault> {
    let (mut wall, mut angle, mut repair) = (None, None, None);
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter.next().ok_or(HELP)?;
        match flag.as_str() {
            "--wall-mm" if wall.is_none() => wall = Some(value.parse::<f64>().map_err(|_| HELP)?),
            "--overhang-deg" if angle.is_none() => {
                angle = Some(value.parse::<f64>().map_err(|_| HELP)?)
            }
            "--repair" if repair.is_none() => repair = Some(Path::new(value)),
            _ => return Err(HELP.into()),
        }
    }
    let wall = wall.unwrap_or(0.8);
    let angle = angle.unwrap_or(45.);
    validate_limits(wall, angle)?;
    if repair.is_some_and(|p| p.extension().and_then(|x| x.to_str()) != Some("json")) {
        return Err("repair requires a new .json output path".into());
    }
    Ok(Options {
        wall,
        angle,
        repair,
    })
}

pub fn validate_limits(wall: f64, angle: f64) -> Result<(), Fault> {
    if !wall.is_finite() || wall <= 0. || !(0.0..=90.).contains(&angle) {
        return Err(
            "wall thickness must be positive and finite, overhang must be 0..90 degrees".into(),
        );
    }
    Ok(())
}

/// Run the manufacturing screen in memory on an already validated scene.
pub fn screen(session: &Session, wall_mm: f64, overhang_deg: f64) -> Result<Value, Fault> {
    validate_limits(wall_mm, overhang_deg)?;
    inspect_meshes(&session.meshes(), wall_mm, overhang_deg)
}

pub(crate) fn inspect_meshes(
    meshes: &[&crate::model::Mesh],
    wall: f64,
    angle: f64,
) -> Result<Value, Fault> {
    if meshes.is_empty() {
        return Err("no parts to check".into());
    }
    if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 2_000_000 {
        return Err("manufacturing checks support up to 2000000 triangles".into());
    }
    let plate = meshes
        .iter()
        .flat_map(|m| {
            m.indices
                .iter()
                .map(|&i| f64::from(m.positions[i as usize][1]))
        })
        .fold(f64::INFINITY, f64::min);
    let mut parts = Vec::new();
    let mut pass = true;
    for mesh in meshes {
        let g = Geometry::new(mesh);
        let stats = g.analyze().stats;
        let overhang = measure::overhang(&g, plate, angle);
        let mut issues = Vec::new();
        if stats.boundary_edges > 0 {
            issues.push("open_boundary");
        }
        if stats.duplicate_faces > 0 {
            issues.push("duplicate_faces");
        }
        if stats.non_manifold_edges > 0 || stats.non_manifold_vertices > 0 {
            issues.push("non_manifold");
        }
        if !stats.oriented() {
            issues.push("orientation");
        }
        if stats.zero_volume_shells > 0 {
            issues.push("zero_volume");
        }
        let walls = if issues.is_empty() {
            measure::walls(&g, wall)
        } else {
            measure::Walls::default()
        };
        if walls.thin_samples > 0 {
            issues.push("thin_wall");
        }
        if walls.opposing_hits == 0 || walls.budget_exhausted {
            issues.push("wall_unverified");
        }
        if overhang.overhang_faces > 0 {
            issues.push("overhang");
        }
        pass &= issues.is_empty();
        let mut part = json!({
            "name":mesh.name,"triangles":g.faces.len(),"vertices":g.points.len(),
            "watertight":stats.watertight(),"orientation_ok":stats.oriented(),
            "issues":issues,"pass":issues.is_empty()
        });
        for details in [json!(stats), json!(walls), json!(overhang)] {
            if let Value::Object(fields) = details {
                part.as_object_mut().unwrap().extend(fields);
            }
        }
        parts.push(part);
    }
    Ok(json!({"pass":pass,"wall_mm":wall,"overhang_deg":angle,
        "build_plate_y_mm":plate*1000., "parts":parts}))
}

/// Serialize the same bounded, editable repair for the CLI and agent tools.
pub(crate) fn repaired_copy(session: &Session) -> Result<(Vec<u8>, Vec<Value>), Fault> {
    let mut scene = session.scene();
    let mut changes = Vec::new();
    for (part, mesh) in scene.parts.iter_mut().zip(session.meshes()) {
        let edits = repair::repair(part, mesh, &mut Geometry::new(mesh));
        changes.push(json!({"name":part.name,"edits":edits}));
    }
    let data = serde_json::to_vec(&scene)?;
    if data.len() as u64 > MAX_SCENE_BYTES {
        return Err("repaired scene exceeds 8 MiB. Repair a smaller selection of parts".into());
    }
    Ok((data, changes))
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let (input, flags) = args.split_first().ok_or(HELP)?;
    if input == "--help" || input == "-h" {
        return Ok(json!({"usage":HELP}));
    }
    let options = options(flags)?;
    let session = read_scene(Path::new(input))?;
    let before = screen(&session, options.wall, options.angle)?;
    let Some(output) = options.repair else {
        return Ok(before);
    };

    let (data, changes) = repaired_copy(&session)?;
    drop(session);
    let mut report = Value::Null;
    write_new(output, &data, |path| {
        let repaired = read_scene(path).map_err(|e| e.message)?;
        report = screen(&repaired, options.wall, options.angle).map_err(|e| e.message)?;
        Ok(())
    })?;
    report["repair"] = json!({"path":output,"changes":changes});
    report["before"] = before;
    Ok(report)
}

/// Repair a disposable print copy. Keep input materials and geometry intact.
pub(crate) fn repair_mesh(mesh: &mut crate::model::Mesh) -> Result<Value, Fault> {
    use crate::model::{self, Indexed, Part, Shape};
    let mut part = Part {
        name: mesh.name.clone(),
        color: None,
        material: None,
        shape: Shape::Mesh(Indexed {
            positions: vec![],
            indices: vec![],
            normals: None,
            texcoords: None,
            colors: None,
        }),
    };
    let edits = repair::repair(&mut part, mesh, &mut Geometry::new(mesh));
    if edits.changed() {
        let mut next = model::generate(&part)?;
        next.color = mesh.color;
        *mesh = next;
    }
    Ok(json!({"name":mesh.name,"edits":edits}))
}
