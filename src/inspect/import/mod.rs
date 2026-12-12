//! Read the default static scene of a self-contained GLB for mechanical analysis.
mod primitives;
mod scene;
mod split;
pub(crate) use split::selected;
pub use split::split;
#[cfg(test)]
mod tests;

use super::access::{data_uri, idx, Document};
use crate::model::Mesh;
use serde_json::{json, Value};

pub struct Imported {
    /// Flat scene ready for animation. Original streams and material bindings are kept.
    pub base: Vec<u8>,
    /// One mesh per instance in active scene order. Positions are in world space.
    /// Only name, positions and indices are populated for geometric queries.
    pub meshes: Vec<Mesh>,
}

/// Import triangles, strips and fans. No file or network lookups are performed.
pub fn glb(bytes: &[u8]) -> Result<Imported, String> {
    if bytes.len() > 256 << 20 {
        return Err("mechanical GLB input exceeds 256 MiB".into());
    }
    let data = Document::from_bytes(bytes.to_vec())?;
    let bin = payload(bytes, &data.doc)?;
    validate(&data.doc)?;
    let (scene, instances) = scene::flatten(&data.doc)?;
    let mut budget = primitives::Budget::default();
    let mut meshes = Vec::with_capacity(instances.len());
    let mut nodes = Vec::with_capacity(instances.len());
    for (node, tr) in instances {
        let name = node["name"].as_str().unwrap().to_owned();
        let id = idx(&node["mesh"])?;
        let mut mesh = Mesh {
            name,
            ..Default::default()
        };
        budget
            .read(&data, id, tr, &mut mesh)
            .map_err(|e| format!("import mesh {id}: {e}"))?;
        meshes.push(mesh);
        nodes.push(node);
    }
    let mut doc = data.doc;
    let mut active = doc["scenes"][scene].take();
    active["nodes"] = json!((0..nodes.len()).collect::<Vec<_>>());
    doc["scene"] = json!(0);
    doc["scenes"] = Value::Array(vec![active]);
    doc["nodes"] = Value::Array(nodes);
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    let meta = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    Ok(Imported {
        base: crate::glb::container(&meta, bin)?,
        meshes,
    })
}

// Document already checked the outer header and JSON length. Retain BIN padding
// because animated accessors must begin at word-aligned offsets.
fn payload<'a>(bytes: &'a [u8], doc: &Value) -> Result<&'a [u8], String> {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let rest = &bytes[20 + n..];
    if !n.is_multiple_of(4)
        || rest.get(4..8) != Some(b"BIN\0")
        || doc["buffers"][0].get("uri").is_some()
    {
        return Err("expected an embedded GLB BIN chunk".into());
    }
    let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
    let len = idx(&doc["buffers"][0]["byteLength"])?;
    if size != rest.len() - 8 || !size.is_multiple_of(4) || len == 0 || size.abs_diff(len) > 3 {
        return Err("invalid GLB BIN length or padding".into());
    }
    Ok(&rest[8..])
}
fn validate(doc: &Value) -> Result<(), String> {
    if doc["asset"]["version"] != "2.0" {
        return Err("expected a glTF 2.0 asset".into());
    }
    for field in ["animations", "skins"] {
        if doc.get(field).is_some() {
            return Err("mechanical inference requires an unrigged static GLB".into());
        }
    }
    for key in ["bufferViews", "accessors", "meshes", "nodes", "scenes"] {
        if !doc[key].is_array() {
            return Err(format!("missing GLB {key}"));
        }
    }
    if let Some(images) = doc.get("images") {
        for image in images.as_array().ok_or("invalid GLB images")? {
            if let Some(uri) = image.get("uri") {
                data_uri(uri.as_str().ok_or("invalid GLB image URI")?)?;
            } else {
                let id = idx(&image["bufferView"])?;
                if doc["bufferViews"].get(id).is_none() {
                    return Err("invalid image view".into());
                }
            }
        }
    }
    Ok(())
}
