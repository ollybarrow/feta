use super::*;
use crate::model::{Contour, Plane, ProfileExtrusion, Shape};
use std::collections::BTreeMap;

pub(super) fn edit_parts(edit: &mut Edit, op: &str, a: &Value, result: &mut Value) -> Result<()> {
    match op {
        "scene_rename" => {
            let names: BTreeMap<&str, &str> = arg(a, "names")?;
            if names.is_empty() {
                return Err("expected at least one old-to-new name pair".into());
            }
            for old in names.keys() {
                index(&edit.scene, old)?;
            }
            for p in &mut edit.scene.parts {
                if let Some(new) = names.get(p.name.as_str()) {
                    p.name = new.to_string();
                }
            }
        }
        "scene_reorder" => {
            let rank: BTreeMap<_, _> = edit
                .selected
                .iter()
                .enumerate()
                .map(|(rank, &i)| (edit.scene.parts[i].name.clone(), rank))
                .collect();
            edit.scene
                .parts
                .sort_by_key(|p| rank.get(&p.name).copied().unwrap_or(MAX_PARTS));
        }
        "scene_extract" => {
            let mut other = Scene {
                name: edit.scene.name.clone(),
                version: 1,
                parts: Vec::new(),
            };
            edit.scene.name = name(a, "name")?.into();
            for (i, p) in std::mem::take(&mut edit.scene.parts)
                .into_iter()
                .enumerate()
            {
                if edit.selected.contains(&i) {
                    edit.scene.parts.push(p);
                } else {
                    other.parts.push(p);
                }
            }
            result["remainder"] = candidate(other)?.0;
        }
        "scene_merge" => {
            let other: Scene = arg(a, "other")?;
            if other.parts.is_empty() || other.parts.len() + edit.scene.parts.len() > MAX_PARTS {
                return Err(
                    "other must be nonempty and merged scene cannot exceed 512 parts".into(),
                );
            }
            let prefix = if a.get("prefix").is_some() {
                name(a, "prefix")?
            } else {
                ""
            };
            let offset = optional(a, "offset", [0.; 3])?;
            for mut part in other.parts {
                part.name.insert_str(0, prefix);
                translate(&mut part, offset);
                edit.scene.parts.push(part);
            }
        }
        "scene_filter" => filter(edit, a)?,
        "scene_deduplicate" => {
            let mut keep: Vec<usize> = Vec::new();
            let parts = &edit.scene.parts;
            for (i, p) in parts.iter().enumerate() {
                if !edit.selected.contains(&i) {
                    continue;
                }
                if !keep.iter().any(|&j| {
                    let q = &parts[j];
                    p.color == q.color && p.material == q.material && p.shape == q.shape
                }) {
                    keep.push(i);
                }
            }
            keep_indices(&mut edit.scene, |i| {
                !edit.selected.contains(&i) || keep.contains(&i)
            });
        }
        "scene_bake" => {
            for &i in &edit.selected {
                mesh::bake(&mut edit.scene.parts[i], edit.meshes[i], &mut edit.baked)?;
            }
        }
        "scene_join" => mesh::join(edit, name(a, "name")?)?,
        "scene_envelope" => {
            let padding = gap(a, "padding")?;
            edit.scene.parts.push(Part {
                name: name(a, "name")?.to_string(),
                color: None,
                material: None,
                shape: Shape::Box {
                    center: center(edit.group),
                    size: span(edit.group).map(|x| x + 2. * padding),
                },
            });
        }
        "scene_material" | "scene_transfer_finish" => appearance::finish(edit, op, a)?,
        "scene_gradient" => appearance::gradient(edit, a)?,
        _ => return Err(format!("unknown modelling tool {op}").into()),
    }
    Ok(())
}

fn filter(edit: &mut Edit, a: &Value) -> Result<()> {
    let contains = if a.get("contains").is_some() {
        name(a, "contains")?
    } else {
        ""
    };
    let shape: &str = optional(a, "shape", "")?;
    if a.get("shape").is_some()
        && !matches!(
            shape,
            "box"
                | "ellipsoid"
                | "mesh"
                | "mesh_buffer"
                | "lathe"
                | "loft"
                | "section_loft"
                | "spline_surface"
                | "spline_panel"
                | "profile_extrusion"
                | "radial_pattern"
        )
    {
        return Err("unknown shape type".into());
    }
    let minimum = if a.get("minSpan").is_some() {
        positive(arg(a, "minSpan")?)?
    } else {
        0.
    };
    if contains.is_empty() && shape.is_empty() && minimum == 0. {
        return Err("provide contains, shape or minSpan".into());
    }
    let invert = optional(a, "invert", false)?;
    let flags: Vec<_> = edit
        .scene
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let kind = match p.shape {
                Shape::Mesh(_) => "mesh",
                Shape::MeshBuffer(_) => "mesh_buffer",
                Shape::Box { .. } => "box",
                Shape::Ellipsoid { .. } => "ellipsoid",
                Shape::Loft { .. } => "loft",
                Shape::Lathe(_) => "lathe",
                Shape::SectionLoft(_) => "section_loft",
                Shape::SplineSurface(_) => "spline_surface",
                Shape::SplinePanel { .. } => "spline_panel",
                Shape::ProfileExtrusion(_) => "profile_extrusion",
                Shape::RadialPattern(_) => "radial_pattern",
            };
            let matches = p.name.contains(contains)
                && (shape.is_empty() || shape == kind)
                && span(edit.bounds[i]).into_iter().any(|x| x >= minimum);
            matches != invert
        })
        .collect();
    keep_indices(&mut edit.scene, |i| flags[i]);
    Ok(())
}

pub(super) fn plate(shape: &mut Shape, k: usize) -> Result<&mut ProfileExtrusion> {
    if let Shape::Box { center, size } = shape {
        let plane = [Plane::Yz, Plane::Xz, Plane::Xy][k];
        let [u, v, _] = plane.axes();
        let mut origin = *center;
        origin[k] -= size[k] / 2.;
        *shape = Shape::ProfileExtrusion(ProfileExtrusion {
            plane,
            origin,
            distance: size[k],
            tolerance: 0.00001,
            holes: vec![],
            profile: Contour::Rectangle {
                center: [0.; 2],
                size: [size[u], size[v]],
                radius: 0.,
            },
        });
    }
    match shape {
        Shape::ProfileExtrusion(s) if s.plane.axes()[2] == k => Ok(s),
        _ => Err("target must be a box or a profile normal to the reference bores".into()),
    }
}
