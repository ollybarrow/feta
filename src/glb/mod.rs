//! Encode named, indexed triangle meshes as a self-contained glTF 2.0 binary.
mod document;
mod measure;
mod payload;
#[cfg(test)]
mod tests;

use crate::model::{surface, Mesh};
use document::{Attributes, GltfMesh, Node, Primitive};
use payload::Payload;

const MAX_LENGTH: u64 = u32::MAX as u64;
const TOO_LARGE: &str = "GLB exceeds supported file size";

pub fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    if meshes.is_empty() {
        return Err("no meshes to export".into());
    }
    let mut payload = Payload::new(meshes.len());
    for (i, &mesh) in meshes.iter().enumerate() {
        let context = |e| format!("mesh {i} {:?}: {e}", mesh.name);
        let bounds = measure::bounds(mesh).map_err(context)?;
        surface::check(mesh).map_err(context)?;
        let position = payload
            .vectors(&mesh.positions, Some(bounds))?
            .expect("validated positions");
        let normal = payload
            .vectors(&mesh.normals, None)?
            .expect("validated normals");
        let indices = payload.index(mesh)?;
        let attributes = Attributes {
            position,
            normal,
            uv: payload.vectors(&mesh.texcoords, None)?,
            color: payload.vectors(&mesh.colors, None)?,
            tangent: payload.vectors(&mesh.tangents, None)?,
        };
        let material = payload.material(mesh).map_err(context)?;
        payload.doc.meshes.push(GltfMesh {
            name: &mesh.name,
            primitives: [Primitive {
                attributes,
                indices,
                material,
            }],
        });
        payload.doc.nodes.push(Node {
            name: &mesh.name,
            mesh: i,
        });
    }
    let binary_size = payload.bytes.len() as u64;
    payload.doc.buffers[0].byte_length = binary_size as usize;
    let metadata = serde_json::to_vec(&payload.doc).map_err(|err| err.to_string())?;
    container(&metadata, &payload.bytes)
}

pub(crate) fn container(metadata: &[u8], binary: &[u8]) -> Result<Vec<u8>, String> {
    let binary_size = binary.len() as u64;
    let json_size = align4(metadata.len() as u64);
    let total = 28 + json_size + binary_size;
    if total > MAX_LENGTH || total > isize::MAX as u64 {
        return Err(TOO_LARGE.into());
    }
    let mut output = Vec::with_capacity(total as usize);
    output.extend_from_slice(b"glTF");
    output.extend_from_slice(&2u32.to_le_bytes());
    output.extend_from_slice(&(total as u32).to_le_bytes());
    output.extend_from_slice(&(json_size as u32).to_le_bytes());
    output.extend_from_slice(b"JSON");
    output.extend_from_slice(metadata);
    output.resize(20 + json_size as usize, b' ');
    output.extend_from_slice(&(binary_size as u32).to_le_bytes());
    output.extend_from_slice(b"BIN\0");
    output.extend_from_slice(binary);
    Ok(output)
}

fn align4(size: u64) -> u64 {
    (size + 3) & !3
}
