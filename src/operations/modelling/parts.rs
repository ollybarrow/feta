use super::*;
use crate::model::{parse_color, Shape, Surface};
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
            result["remainder"] = validated(other)?;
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
                geometry::bake(&mut edit.scene.parts[i], edit.meshes[i], &mut edit.baked)?;
            }
        }
        "scene_join" => join(edit, name(a, "name")?)?,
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
        "scene_material" | "scene_transfer_finish" => finish(edit, op, a)?,
        "scene_gradient" => gradient(edit, a)?,
        _ => return Err(format!("unknown modelling tool {op}").into()),
    }
    Ok(())
}

fn keep_indices(scene: &mut Scene, keep: impl Fn(usize) -> bool) {
    let mut indices = 0..;
    scene.parts.retain(|_| keep(indices.next().unwrap()));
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

fn join(edit: &mut Edit, new_name: &str) -> Result<()> {
    if edit.selected.len() < 2 {
        return Err("join requires at least two parts".into());
    }
    let first = edit.selected[0];
    let mut joined = edit.scene.parts[first].clone();
    geometry::bake(&mut joined, edit.meshes[first], &mut edit.baked)?;
    joined.name = new_name.to_owned();
    let Shape::Mesh(dest) = &mut joined.shape else {
        unreachable!()
    };
    for &i in &edit.selected[1..] {
        let p = &mut edit.scene.parts[i];
        if joined.material != p.material || joined.color != p.color {
            return Err("join requires identical authored materials and colours".into());
        }
        geometry::bake(p, edit.meshes[i], &mut edit.baked)?;
        let Shape::Mesh(src) = &mut p.shape else {
            unreachable!()
        };
        let base = dest.positions.len() as u32;
        for &index in &src.indices {
            dest.indices.push(index + base);
        }
        dest.positions.append(&mut src.positions);
        fn append<T>(dest: &mut Option<Vec<T>>, src: &mut Option<Vec<T>>) -> Result<()> {
            match (dest, src) {
                (Some(a), Some(b)) => a.append(b),
                (None, None) => (),
                _ => return Err("join requires matching normals, UV and colour channels".into()),
            }
            Ok(())
        }
        append(&mut dest.normals, &mut src.normals)?;
        append(&mut dest.texcoords, &mut src.texcoords)?;
        append(&mut dest.colors, &mut src.colors)?;
    }
    edit.scene.parts[first] = joined;
    keep_indices(&mut edit.scene, |i| {
        i == first || !edit.selected.contains(&i)
    });
    Ok(())
}

fn finish(edit: &mut Edit, op: &str, a: &Value) -> Result<()> {
    let transfer = op == "scene_transfer_finish";
    let (material, color) = if transfer {
        let p = &edit.scene.parts[index(&edit.scene, arg(a, "reference")?)?];
        (p.material.clone(), p.color.clone())
    } else {
        let color = a.get("color").map(|_| arg(a, "color")).transpose()?;
        parse_color(color.as_deref())?;
        (Some(arg::<Surface>(a, "material")?), color)
    };
    if encoded_size(&material)? * edit.selected.len() > MAX_BYTES {
        return Err("material copies exceed load request byte limit".into());
    }
    for &i in &edit.selected {
        let p = &mut edit.scene.parts[i];
        p.material.clone_from(&material);
        if transfer || color.is_some() {
            p.color.clone_from(&color);
        }
    }
    Ok(())
}

fn gradient(edit: &mut Edit, a: &Value) -> Result<()> {
    fn rgb(hex: &str) -> Result<V> {
        parse_color(Some(hex))?;
        let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64;
        Ok([byte(1), byte(3), byte(5)])
    }
    let from = rgb(arg(a, "from")?)?;
    let to = rgb(arg(a, "to")?)?;
    let k = axis(a)?;
    let position = |i: usize| center(edit.bounds[i])[k];
    let (low, high) = edit
        .selected
        .iter()
        .map(|&i| position(i))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    if low == high {
        return Err("gradient needs distinct centre coordinates".into());
    }
    for &i in &edit.selected {
        let fraction = (position(i) - low) / (high - low);
        let [r, g, b] = add(from, scale(sub(to, from), fraction)).map(|x| x.round() as u8);
        edit.scene.parts[i].color = Some(format!("#{r:02X}{g:02X}{b:02X}"));
    }
    Ok(())
}
