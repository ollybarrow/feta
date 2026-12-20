//! Named material alternatives on the same geometry, via KHR_materials_variants.
mod gallery;
pub use gallery::gallery;
mod plan;
mod select;
#[cfg(test)]
mod tests;
pub use select::{list, select};

use super::{chunks, container};
use crate::inspect::access::idx;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

const EXT: &str = "KHR_materials_variants";

fn read(bytes: &[u8]) -> Result<(Value, &[u8]), String> {
    let (doc, _) = chunks::metadata(bytes)?;
    if doc["asset"]["version"] != "2.0" {
        return Err("expected glTF 2.0".into());
    }
    for field in ["buffers", "images"] {
        if let Some(array) = doc.get(field) {
            for item in array.as_array().ok_or("invalid GLB resources")? {
                if item.get("uri").is_some() {
                    return Err("looks requires embedded GLB buffer views".into());
                }
            }
        }
    }
    let bin = chunks::payload(bytes, &doc)?;
    Ok((doc, bin))
}

fn write(doc: &Value, bin: &[u8]) -> Result<Vec<u8>, String> {
    let meta = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    container(&meta, bin)
}

// Only called with fresh output of standard or packed. Each named part has
// its own mesh and primitive, even when the packer shares base materials.
pub(crate) fn apply(bytes: Vec<u8>, plan: &Value) -> Result<Vec<u8>, String> {
    let variants = plan::parse(plan)?;
    let (mut doc, bin) = read(&bytes)?;
    let mut parts = HashMap::new();
    for node in doc["nodes"].as_array().ok_or("missing nodes")? {
        let name = node["name"].as_str().ok_or("missing part name")?;
        if parts.insert(name.to_owned(), idx(&node["mesh"])?).is_some() {
            return Err(format!("ambiguous part name {name:?}"));
        }
    }

    let mut materials = doc["materials"].take();
    let palette = materials.as_array_mut().ok_or("missing materials")?;
    let mut ids = HashMap::new();
    for (i, mat) in palette.iter().enumerate() {
        ids.insert(mat.to_string(), i);
    }
    let mut names = Vec::new();
    // Group equal material bindings in each primitive without merging parts.
    let mut mappings = BTreeMap::<usize, BTreeMap<usize, Vec<usize>>>::new();
    for (number, variant) in variants.into_iter().enumerate() {
        for change in variant.changes {
            for name in &change.parts {
                let mesh = *parts.get(name).ok_or_else(|| {
                    format!("unknown part {name:?} in variant {:?}", variant.name)
                })?;
                let prim = &doc["meshes"][mesh]["primitives"][0];
                let base = idx(&prim["material"])?;
                let mat = change.apply(palette[base].clone())?;
                let material = *ids.entry(mat.to_string()).or_insert_with(|| {
                    palette.push(mat);
                    palette.len() - 1
                });
                mappings
                    .entry(mesh)
                    .or_default()
                    .entry(material)
                    .or_default()
                    .push(number);
            }
        }
        names.push(json!({"name":variant.name}));
    }
    for (mesh, bindings) in mappings {
        let entries: Vec<_> = bindings
            .into_iter()
            .map(|(material, variants)| json!({"material":material,"variants":variants}))
            .collect();
        doc["meshes"][mesh]["primitives"][0]["extensions"][EXT] = json!({"mappings":entries});
    }
    doc["materials"] = materials;
    doc["extensions"][EXT] = json!({"variants":names});
    if doc.get("extensionsUsed").is_none() {
        doc["extensionsUsed"] = json!([]);
    }
    doc["extensionsUsed"]
        .as_array_mut()
        .ok_or("invalid GLB extensionsUsed")?
        .push(json!(EXT));
    write(&doc, bin)
}
