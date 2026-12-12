//! Reconstruct an editable indexed part per flattened GLB instance.
//! Positions and triangulation come from the same importer used for mechanics.
mod material;
#[cfg(test)]
mod tests;
mod textures;

use super::{
    access::{idx, Document},
    import::Imported,
    math::{Transform, V},
};
use crate::model::{Indexed, Mesh, Part, Shape};
use serde_json::Value;
use textures::Images;

/// Convert a static import to native fallback geometry with world-space normals,
/// linear vertex colors, a UV channel and embedded metallic-roughness materials.
pub fn parts(input: &Imported) -> Result<Vec<Part>, String> {
    let d = Document::from_bytes(input.base.clone())?;
    for extension in d.doc["extensionsRequired"].as_array().into_iter().flatten() {
        if !matches!(
            extension.as_str(),
            Some("KHR_mesh_quantization" | "EXT_meshopt_compression")
        ) {
            return Err(format!("unsupported required GLB extension {extension}"));
        }
    }
    let nodes = d.doc["nodes"].as_array().ok_or("missing imported nodes")?;
    if nodes.len() != input.meshes.len() {
        return Err("expected matching nodes and flattened meshes".into());
    }
    let mut images = Images::default();
    let mut budget = crate::session::MAX_VERTICES;
    nodes
        .iter()
        .zip(&input.meshes)
        .map(|(node, m)| {
            let part = recover(&d, node, m, &mut images, &mut budget);
            part.map_err(|e| format!("recover {:?}: {e}", m.name))
        })
        .collect()
}

fn recover(
    d: &Document,
    node: &Value,
    m: &Mesh,
    images: &mut Images,
    budget: &mut usize,
) -> Result<Part, String> {
    let tr = Transform::node(node)?;
    let list = d.doc["meshes"][idx(&node["mesh"])?]["primitives"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("missing primitives")?;
    if list
        .iter()
        .any(|p| p.get("material") != list[0].get("material"))
    {
        return Err("separate primitives by material before recovery".into());
    }
    let (color, surface) = material::read(d, list[0].get("material"), images)?;
    let first = &list[0]["attributes"];
    let has = |k: &str| first.get(k).is_some();
    let size = if has("NORMAL") {
        m.positions.len()
    } else {
        m.indices.len()
    };
    *budget = budget
        .checked_sub(size)
        .ok_or("recovery exceeds the editable scene vertex limit")?;
    let mut shape = Indexed {
        positions: m.positions.iter().map(|p| p.map(f64::from)).collect(),
        indices: m.indices.clone(),
        normals: has("NORMAL").then(Vec::new),
        texcoords: has("TEXCOORD_0").then(Vec::new),
        colors: has("COLOR_0").then(Vec::new),
    };
    if tr.mirrored() {
        for tri in shape.indices.chunks_exact_mut(3) {
            tri.swap(1, 2)
        }
    }
    for p in list {
        attributes(d, p, tr, &mut shape)?;
    }
    if surface.alpha_mode.is_none() {
        // OPAQUE ignores vertex alpha. Feta would otherwise infer BLEND.
        for c in shape.colors.iter_mut().flatten() {
            c[3] = 1.;
        }
    }
    if surface.textures().iter().any(Option::is_some) && shape.texcoords.is_none() {
        return Err("textured primitive needs TEXCOORD_0".into());
    }
    if shape.normals.is_none() {
        flat_shade(&mut shape)?;
    }
    Ok(Part {
        name: m.name.clone(),
        color: Some(color),
        material: Some(surface),
        shape: Shape::Mesh(shape),
    })
}

fn attributes(d: &Document, p: &Value, tr: Transform, shape: &mut Indexed) -> Result<(), String> {
    let a = &p["attributes"];
    for key in a.as_object().ok_or("missing attributes")?.keys() {
        if !matches!(
            key.as_str(),
            "POSITION" | "NORMAL" | "TANGENT" | "TEXCOORD_0" | "COLOR_0"
        ) {
            return Err(format!("unsupported editable attribute {key}"));
        }
    }
    let n = d.accessor(&a["POSITION"])?.count;
    let attribute = |key: &str, expected: bool, dims: &[usize]| {
        let access = a.get(key).map(|id| d.accessor(id)).transpose()?;
        if access.is_some() != expected
            || access
                .as_ref()
                .is_some_and(|v| v.count != n || !dims.contains(&v.dims))
        {
            return Err(format!("inconsistent {key} across primitives"));
        }
        Ok(access)
    };
    let normal = attribute("NORMAL", shape.normals.is_some(), &[3])?;
    let uv = attribute("TEXCOORD_0", shape.texcoords.is_some(), &[2])?;
    let color = attribute("COLOR_0", shape.colors.is_some(), &[3, 4])?;
    // The importer compacts each primitive in source vertex order. This also
    // handles disconnected islands that share the full original attribute set.
    let mut used = vec![p.get("indices").is_none(); n];
    if let Some(id) = p.get("indices") {
        let list = d.accessor(id)?;
        for i in 0..list.count {
            *used
                .get_mut(list.index(i)? as usize)
                .ok_or("invalid vertex index")? = true;
        }
    }
    for (i, keep) in used.into_iter().enumerate() {
        if !keep {
            continue;
        }
        if let (Some(src), Some(dst)) = (&normal, &mut shape.normals) {
            let v = tr.normal(V(src.get(i, 0), src.get(i, 1), src.get(i, 2)));
            if v.dot(v) == 0. || !v.finite() {
                return Err("invalid transformed normal".into());
            }
            dst.push(v.array().map(f64::from));
        }
        if let (Some(src), Some(dst)) = (&uv, &mut shape.texcoords) {
            let pair = [src.get(i, 0), src.get(i, 1)];
            if !pair.iter().all(|v| v.is_finite()) {
                return Err("invalid texture coordinates".into());
            }
            dst.push(pair);
        }
        if let (Some(src), Some(dst)) = (&color, &mut shape.colors) {
            let rgba = std::array::from_fn(|k| if k < src.dims { src.get(i, k) } else { 1. });
            if !rgba.iter().all(|c| (0.0..=1.0).contains(c)) {
                return Err("invalid vertex color".into());
            }
            dst.push(rgba);
        }
    }
    Ok(())
}

// glTF primitives without normals use flat shading. Give each face its own
// corners so native normal generation cannot smooth across a shared edge.
fn flat_shade(shape: &mut Indexed) -> Result<(), String> {
    fn corners<T: Copy>(values: &mut Vec<T>, ids: &[u32]) -> Result<(), String> {
        *values = ids
            .iter()
            .map(|&i| {
                values
                    .get(i as usize)
                    .copied()
                    .ok_or_else(|| "missing vertex attribute".to_owned())
            })
            .collect::<Result<_, _>>()?;
        Ok(())
    }
    corners(&mut shape.positions, &shape.indices)?;
    if let Some(uv) = &mut shape.texcoords {
        corners(uv, &shape.indices)?;
    }
    if let Some(colors) = &mut shape.colors {
        corners(colors, &shape.indices)?;
    }
    shape.indices = (0..shape.indices.len() as u32).collect();
    Ok(())
}
