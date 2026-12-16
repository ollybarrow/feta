//! Repack a static GLB without moving triangles between named parts.
mod attributes;
mod clean;
mod cli;
mod shared;
mod streams;
#[cfg(test)]
mod tests;

pub use cli::run;

use crate::{
    inspect::access::{idx, Document},
    operations::Fault,
};
use clean::Geometry;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use streams::Streams;

fn materials(doc: &mut Value) -> Result<Vec<usize>, String> {
    let mut ids = HashMap::new();
    let mut map = Vec::new();
    if let Some(list) = doc.get_mut("materials") {
        let items = list.as_array_mut().ok_or("invalid material list")?;
        for item in std::mem::take(items) {
            let id = ids.entry(item.to_string()).or_insert_with(|| {
                items.push(item);
                items.len() - 1
            });
            map.push(*id);
        }
    }
    Ok(map)
}

// A quantization transform belongs only on a unique, untransformed leaf.
fn leaves(doc: &Value, count: usize) -> Result<Vec<Option<usize>>, String> {
    let mut refs = vec![0; count];
    let mut result = vec![None; count];
    let nodes = doc["nodes"].as_array().ok_or("missing nodes")?;
    for (i, node) in nodes.iter().enumerate() {
        if let Some(id) = node.get("mesh") {
            let m = idx(id)?;
            let uses = refs.get_mut(m).ok_or("unknown mesh")?;
            *uses += 1;
            let plain = [
                "children",
                "camera",
                "scale",
                "translation",
                "rotation",
                "matrix",
                "extensions",
            ]
            .iter()
            .all(|key| node.get(*key).is_none());
            result[m] = (*uses == 1 && plain).then_some(i);
        }
    }
    Ok(result)
}

#[derive(Default)]
struct Counts {
    triangles: usize,
    vertices: usize,
    materials: usize,
}

impl Counts {
    fn add(&mut self, g: &Geometry) {
        self.triangles += g.indices.len() / 3;
        self.vertices += g.count();
    }
}

fn optimize(
    input: &Document,
    packed: bool,
    keep: &HashSet<&str>,
    compact: bool,
) -> Result<(Vec<u8>, Counts, Counts), Fault> {
    let mut doc = input.doc.clone();
    let coat = doc
        .get("extensionsUsed")
        .is_some_and(|v| v == &json!(["KHR_materials_clearcoat"]));
    if (!coat && doc.get("extensionsUsed").is_some())
        || ["animations", "skins", "extensionsRequired", "extensions"]
            .iter()
            .any(|key| doc.get(*key).is_some())
    {
        return Err(
            "optimize expects a static core GLB or optional clearcoat without skins or animations"
                .into(),
        );
    }
    let mut streams = Streams::new(packed);
    if let Some(images) = doc.get_mut("images") {
        for im in images.as_array_mut().ok_or("invalid images")? {
            if im.get("uri").is_some() {
                return Err("use bufferView images embedded in the GLB".into());
            }
            let bytes = input.view(idx(&im["bufferView"])?)?;
            im["bufferView"] = json!(streams.image(bytes));
        }
    }
    let remap = materials(&mut doc)?;
    let mut before = Counts {
        materials: remap.len(),
        ..Counts::default()
    };
    let mut after = Counts {
        materials: doc["materials"].as_array().map_or(0, Vec::len),
        ..Counts::default()
    };
    let mut matched = HashSet::new();
    let mut accessors = shared::Table::new(compact);
    let mut quantized = false;
    let mut meshes = doc["meshes"].take();
    let list = meshes.as_array_mut().ok_or("missing meshes")?;
    let nodes = leaves(&doc, list.len())?;
    for (m, mesh) in list.iter_mut().enumerate() {
        if compact {
            mesh.as_object_mut().ok_or("invalid mesh")?.remove("name");
        }
        let mut protected = false;
        if let Some(i) = nodes[m] {
            for name in [&mesh["name"], &doc["nodes"][i]["name"]]
                .into_iter()
                .filter_map(Value::as_str)
            {
                if let Some(&part) = keep.get(name) {
                    matched.insert(part);
                    protected = true;
                }
            }
        }
        let parts = mesh["primitives"]
            .as_array_mut()
            .filter(|v| !v.is_empty())
            .ok_or("missing primitives")?;
        let single = parts.len() == 1;
        for p in parts {
            let material = if let Some(mat) = p.get_mut("material") {
                let id = *remap.get(idx(mat)?).ok_or("unknown material")?;
                *mat = json!(id);
                &doc["materials"][id]
            } else {
                &Value::Null
            };
            let mut g = Geometry::read(input, p)?;
            before.add(&g);
            if before.triangles > 12_000_000 {
                return Err("too many triangles".into());
            }
            g.clean(material["alphaMode"] != "BLEND")?;
            if packed {
                g.trim_uvs(p, material);
            }
            after.add(&g);
            let node = nodes[m]
                .filter(|_| packed && single && !protected)
                .map(|i| &mut doc["nodes"][i]);
            quantized |= g.emit(p, node, packed, &mut streams, &mut accessors);
        }
    }
    if let Some(unknown) = keep.difference(&matched).next() {
        return Err(format!("no eligible mesh or node named {unknown:?}").into());
    }
    doc["meshes"] = meshes;
    doc["accessors"] = Value::Array(accessors.entries);
    if packed {
        let mut ext = vec!["EXT_meshopt_compression"];
        if quantized {
            ext.push("KHR_mesh_quantization");
        }
        doc["extensionsRequired"] = json!(ext);
        if coat {
            ext.push("KHR_materials_clearcoat");
        }
        doc["extensionsUsed"] = json!(ext);
    }
    let bin = streams.finish(&mut doc)?;
    let bytes = crate::glb::container(&serde_json::to_vec(&doc)?, &bin)?;
    Ok((bytes, before, after))
}

/// Compress a freshly tessellated level without a temporary source GLB.
pub(crate) fn pack_glb(
    raw: Vec<u8>,
    keep: &HashSet<&str>,
) -> Result<(Vec<u8>, usize, usize), Fault> {
    let input = Document::from_bytes(raw)?;
    let (bytes, _, after) = optimize(&input, true, keep, true)?;
    Ok((bytes, after.triangles, after.vertices))
}

pub(crate) fn from_bytes(raw: Vec<u8>, packed: bool, names: &[String]) -> Result<Vec<u8>, Fault> {
    if !packed && !names.is_empty() {
        return Err("keepPositions requires meshopt".into());
    }
    let keep = names.iter().map(String::as_str).collect();
    let input = Document::from_bytes(raw)?;
    let (bytes, _, _) = optimize(&input, packed, &keep, false)?;
    crate::inspect::bounds_from_bytes(bytes.clone())?;
    Ok(bytes)
}
