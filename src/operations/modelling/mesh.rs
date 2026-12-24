use super::{keep_indices, Edit, Mesh, Part, Result};
use crate::model::{self, Indexed, Shape};

/// Bake source geometry before any procedural finish. Generating from a
/// finished mesh could apply weathering twice on the next load.
pub(super) fn bake(part: &mut Part, source: &Mesh, baked: &mut Vec<String>) -> Result<()> {
    match &part.shape {
        Shape::Mesh(_) => return Ok(()),
        Shape::MeshBuffer(buffer) => part.shape = Shape::Mesh(buffer.expand()?),
        _ => {
            let raw;
            let mesh = if part
                .material
                .as_ref()
                .is_some_and(|m| m.preset.is_some() || m.detail.is_some())
            {
                let material = part.material.take();
                raw = model::generate(part)?;
                part.material = material;
                &raw
            } else {
                source
            };
            part.shape = indexed(mesh);
        }
    }
    baked.push(part.name.clone());
    Ok(())
}

pub(super) fn indexed(mesh: &Mesh) -> Shape {
    Shape::Mesh(Indexed {
        positions: mesh.positions.iter().map(|p| p.map(f64::from)).collect(),
        normals: Some(mesh.normals.iter().map(|n| n.map(f64::from)).collect()),
        indices: mesh.indices.clone(),
        texcoords: (!mesh.texcoords.is_empty()).then(|| mesh.texcoords.clone()),
        colors: (!mesh.colors.is_empty()).then(|| mesh.colors.clone()),
    })
}

pub(super) fn join(edit: &mut Edit, new_name: &str) -> Result<()> {
    if edit.selected.len() < 2 {
        return Err("join requires at least two parts".into());
    }
    let first = edit.selected[0];
    let mut joined = edit.scene.parts[first].clone();
    bake(&mut joined, edit.meshes[first], &mut edit.baked)?;
    joined.name = new_name.to_owned();
    let Shape::Mesh(dest) = &mut joined.shape else {
        unreachable!()
    };
    for &i in &edit.selected[1..] {
        let p = &mut edit.scene.parts[i];
        if joined.material != p.material || joined.color != p.color {
            return Err("join requires identical authored materials and colours".into());
        }
        bake(p, edit.meshes[i], &mut edit.baked)?;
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
