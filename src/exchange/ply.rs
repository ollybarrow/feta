//! A binary PLY with one vertex table and a part ID on each triangle.
use super::rgba8;
use crate::model::Mesh;
use std::fmt::Write;

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let vertices: usize = meshes.iter().map(|m| m.positions.len()).sum();
    let faces: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
    if vertices > i32::MAX as usize {
        return Err("PLY vertex indices exceed signed 32-bit range".into());
    }
    let normals = meshes.iter().any(|m| !m.normals.is_empty());
    let mut header =
        String::from("ply\nformat binary_little_endian 1.0\ncomment Feta, metres, Y up\n");
    for (id, mesh) in meshes.iter().enumerate() {
        if normals && mesh.normals.is_empty() {
            return Err(format!(
                "part {:?}: PLY requires normals for every part or none",
                mesh.name
            ));
        }
        // PLY headers must be ASCII even with a binary payload.
        writeln!(
            header,
            "comment part {id} \"{}\"",
            mesh.name.escape_default()
        )
        .unwrap();
    }
    writeln!(header, "element vertex {vertices}").unwrap();
    header.push_str("property float x\nproperty float y\nproperty float z\n");
    if normals {
        header.push_str("property float nx\nproperty float ny\nproperty float nz\n");
    }
    header.push_str(
        "property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n",
    );
    writeln!(header, "element face {faces}").unwrap();
    header.push_str("property list uchar int vertex_indices\nproperty int part_id\nend_header\n");
    let mut out = header.into_bytes();
    let stride = if normals { 28 } else { 16 };
    let bytes = vertices
        .checked_mul(stride)
        .and_then(|n| n.checked_add(17 * faces))
        .ok_or("PLY size overflow")?;
    out.try_reserve_exact(bytes)
        .map_err(|_| "PLY file too large")?;
    for mesh in meshes {
        let base = rgba8(mesh.color);
        for (i, p) in mesh.positions.iter().enumerate() {
            for x in p.iter().chain(mesh.normals.get(i).into_iter().flatten()) {
                out.extend(x.to_le_bytes());
            }
            // Multiply linear colour factors before applying the sRGB transfer.
            let color = mesh.colors.get(i).map_or(base, |v| {
                rgba8(std::array::from_fn(|j| mesh.color[j] * v[j]))
            });
            out.extend(color);
        }
    }
    let mut offset = 0;
    for (part, mesh) in meshes.iter().enumerate() {
        for triangle in mesh.indices.chunks_exact(3) {
            out.push(3);
            for &i in triangle {
                out.extend((offset + i as i32).to_le_bytes());
            }
            out.extend((part as i32).to_le_bytes());
        }
        offset += mesh.positions.len() as i32;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> Mesh {
        Mesh {
            name: "face".into(),
            positions: vec![[0.125, 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 2],
            normals: vec![[0., 0., 1.]; 3],
            color: [1., 0.5, 0., 0.5],
            ..Default::default()
        }
    }

    #[test]
    fn global_faces_normals_and_linear_colour_multiplication() {
        let a = triangle();
        let b = Mesh {
            name: "café".into(),
            colors: vec![[0.5; 4]; 3],
            ..triangle()
        };
        let data = encode(&[&a, &b]).unwrap();
        let (header, body) = data.split_at(data.len() - 6 * 28 - 2 * 17);
        let header = std::str::from_utf8(header).unwrap();
        assert!(header.is_ascii());
        assert!(header.starts_with("ply\nformat binary_little_endian 1.0\n"));
        assert!(header.contains("element vertex 6\n"));
        assert!(header.contains("element face 2\n"));
        assert!(header.contains("comment part 1 \"caf\\u{e9}\""));
        assert!(header.ends_with("property int part_id\nend_header\n"));
        assert_eq!(body[..4], 0.125f32.to_le_bytes());
        assert_eq!(body[20..24], 1f32.to_le_bytes());
        assert_eq!(body[24..28], [255, 188, 0, 128]);
        assert_eq!(body[108..112], [188, 137, 0, 64]);
        for (id, face) in body[6 * 28..].chunks_exact(17).enumerate() {
            assert_eq!(face[0], 3);
            let i = id as i32;
            assert_eq!(
                face[1..],
                [3 * i, 3 * i + 1, 3 * i + 2, i]
                    .map(i32::to_le_bytes)
                    .as_flattened()[..]
            );
        }
    }

    #[test]
    fn raw_mesh_without_normals_omits_the_channel() {
        let mut mesh = triangle();
        mesh.normals.clear();
        let data = encode(&[&mesh]).unwrap();
        assert!(data[..data.len() - 3 * 16 - 17].ends_with(b"end_header\n"));
        assert!(encode(&[&mesh, &triangle()]).is_err());
    }
}
