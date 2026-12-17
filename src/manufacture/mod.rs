//! Per-part printability screening of an editable scene.
mod cli;
pub use cli::{run, HELP};
mod measure;
mod repair;
pub(crate) mod topology;

use crate::{
    operations::{Fault, MAX_SCENE_BYTES},
    session::Session,
};
use serde_json::{json, Value};
use topology::Geometry;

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
