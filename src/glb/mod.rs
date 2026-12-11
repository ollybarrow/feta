//! Encode named, indexed triangle meshes as a self-contained glTF 2.0 binary.
mod document;
mod measure;
#[cfg(test)]
mod tests;

use crate::model::Mesh;
use document::*;

const MAX_LENGTH: u64 = u32::MAX as u64;
const TOO_LARGE: &str = "GLB exceeds supported file size";

pub fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    if meshes.is_empty() {
        return Err("no meshes to export".into());
    }
    let count = meshes.len();
    let mut doc = Document {
        asset: Asset {
            version: "2.0",
            generator: "Formtwig",
        },
        scene: 0,
        scenes: [Scene {
            nodes: (0..count).collect(),
        }],
        nodes: Vec::with_capacity(count),
        meshes: Vec::with_capacity(count),
        materials: Vec::with_capacity(count),
        accessors: Vec::new(),
        buffer_views: Vec::new(),
        buffers: [Buffer { byte_length: 0 }],
    };
    let mut binary_size: u64 = 0;
    for (i, mesh) in meshes.iter().copied().enumerate() {
        let (min, max) =
            measure::bounds(mesh).map_err(|e| format!("mesh {i} {:?}: {e}", mesh.name))?;
        let wide = mesh.positions.len() > u16::MAX as usize;
        let vectors = mesh.positions.len() as u64 * 12;
        let indices = mesh.indices.len() as u64 * if wide { 4 } else { 2 };
        let offset = binary_size;
        binary_size += vectors * 2 + align4(indices);
        if binary_size > MAX_LENGTH {
            return Err(TOO_LARGE.into());
        }
        let base = doc.accessors.len();
        for (start, length, target) in [
            (offset, vectors, 34962),
            (offset + vectors, vectors, 34962),
            (offset + 2 * vectors, indices, 34963),
        ] {
            doc.buffer_views.push(View {
                buffer: 0,
                byte_offset: start as usize,
                byte_length: length as usize,
                target,
            });
        }
        for (index, bound_min, bound_max) in [(base, Some(min), Some(max)), (base + 1, None, None)]
        {
            doc.accessors.push(Accessor {
                buffer_view: index,
                component_type: 5126,
                count: mesh.positions.len(),
                kind: "VEC3",
                min: bound_min,
                max: bound_max,
            });
        }
        doc.accessors.push(Accessor {
            buffer_view: base + 2,
            component_type: if wide { 5125 } else { 5123 },
            count: mesh.indices.len(),
            kind: "SCALAR",
            min: None,
            max: None,
        });
        let primitive = Primitive {
            attributes: Attributes {
                position: base,
                normal: base + 1,
            },
            indices: base + 2,
            material: i,
        };
        doc.meshes.push(GltfMesh {
            name: &mesh.name,
            primitives: [primitive],
        });
        doc.nodes.push(Node {
            name: &mesh.name,
            mesh: i,
        });
        doc.materials.push(Material {
            pbr_metallic_roughness: Pbr {
                base_color_factor: mesh.color,
                metallic_factor: 0,
                roughness_factor: 1,
            },
            alpha_mode: (mesh.color[3] < 1.0).then_some("BLEND"),
        });
    }
    doc.buffers[0].byte_length = binary_size as usize;
    let metadata = serde_json::to_vec(&doc).map_err(|err| err.to_string())?;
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
    output.extend_from_slice(&metadata);
    output.resize(20 + json_size as usize, b' ');
    output.extend_from_slice(&(binary_size as u32).to_le_bytes());
    output.extend_from_slice(b"BIN\0");
    for &mesh in meshes {
        for &value in mesh.positions.iter().chain(&mesh.normals).flatten() {
            output.extend_from_slice(&value.to_le_bytes());
        }
        if mesh.positions.len() > u16::MAX as usize {
            for &index in &mesh.indices {
                output.extend_from_slice(&index.to_le_bytes());
            }
        } else {
            for &index in &mesh.indices {
                output.extend_from_slice(&(index as u16).to_le_bytes());
            }
        }
        output.resize(align4(output.len() as u64) as usize, 0);
    }
    debug_assert_eq!(output.len(), total as usize);
    Ok(output)
}

fn align4(size: u64) -> u64 {
    (size + 3) & !3
}
