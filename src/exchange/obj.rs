//! Self-contained Wavefront OBJ in metres, matching the reverse importer.
use crate::model::Mesh;
use std::{collections::HashSet, fmt::Write};

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let mut out = String::from("# Feta OBJ, metres, Y up\n");
    let mut reserved: HashSet<_> = meshes.iter().map(|m| m.name.clone()).collect();
    let mut serial = 1;
    // OBJ has three independent, one-based index spaces shared by all objects.
    let (mut vertex, mut uv, mut normal) = (1, 1, 1);
    for mesh in meshes {
        let n = mesh.positions.len();
        if !mesh.normals.is_empty()
            && (mesh.normals.len() != n
                || mesh
                    .normals
                    .iter()
                    .any(|v| *v == [0.; 3] || !v.iter().all(|x| x.is_finite())))
        {
            return Err(format!("part {:?}: invalid OBJ normals", mesh.name));
        }
        if !mesh.texcoords.is_empty()
            && (mesh.texcoords.len() != n
                || !mesh.texcoords.iter().flatten().all(|x| x.is_finite()))
        {
            return Err(format!(
                "part {:?}: invalid OBJ texture coordinates",
                mesh.name
            ));
        }

        // '#' starts a comment and '\' can continue a line. Avoid stealing
        // another object's name if replacing either character causes a clash.
        let mut name = mesh.name.replace(['#', '\\'], "_");
        if name != mesh.name && !reserved.insert(name.clone()) {
            loop {
                name = format!("part_{serial:04}");
                serial += 1;
                if reserved.insert(name.clone()) {
                    break;
                }
            }
        }
        writeln!(out, "o {name}").unwrap();
        for [x, y, z] in &mesh.positions {
            writeln!(out, "v {x} {y} {z}").unwrap();
        }
        for [u, v] in &mesh.texcoords {
            writeln!(out, "vt {u} {v}").unwrap();
        }
        for [x, y, z] in &mesh.normals {
            writeln!(out, "vn {x} {y} {z}").unwrap();
        }
        for triangle in mesh.indices.chunks_exact(3) {
            out.push('f');
            for &index in triangle {
                let i = index as usize;
                write!(out, " {}", vertex + i).unwrap();
                if !mesh.texcoords.is_empty() {
                    write!(out, "/{}", uv + i).unwrap();
                } else if !mesh.normals.is_empty() {
                    out.push('/');
                }
                if !mesh.normals.is_empty() {
                    write!(out, "/{}", normal + i).unwrap();
                }
            }
            out.push('\n');
        }
        vertex += n;
        uv += mesh.texcoords.len();
        normal += mesh.normals.len();
    }
    Ok(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(name: &str) -> Mesh {
        Mesh {
            name: name.into(),
            positions: vec![[0.; 3], [0.125, 0., 0.], [0., 0.25, 0.]],
            indices: vec![1, 2, 0],
            ..Mesh::default()
        }
    }

    #[test]
    fn global_indices_track_each_attribute_independently() {
        let plain = triangle("plain");
        let mut textured = triangle("badge #1");
        textured.texcoords = vec![[0., 0.25], [1., 0.], [0., 1.]];
        let mut smooth = triangle("rim\\");
        smooth.normals = vec![[0., 0., 1.]; 3];
        let mut both = triangle("front panel");
        both.normals.clone_from(&smooth.normals);
        both.texcoords.clone_from(&textured.texcoords);
        let obj = String::from_utf8(encode(&[&plain, &textured, &smooth, &both]).unwrap()).unwrap();
        assert!(obj.contains("v 0.125 0 0\n"));
        assert!(obj.contains("vt 0 0.25\n"));
        assert!(obj.contains("vn 0 0 1\n"));
        assert_eq!(
            obj.lines()
                .filter(|s| s.starts_with("o ") || s.starts_with("f "))
                .collect::<Vec<_>>(),
            [
                "o plain",
                "f 2 3 1",
                "o badge _1",
                "f 5/2 6/3 4/1",
                "o rim_",
                "f 8//2 9//3 7//1",
                "o front panel",
                "f 11/5/5 12/6/6 10/4/4",
            ]
        );
    }

    #[test]
    fn escaped_names_stay_distinct() {
        let obj = encode(&[&triangle("a#b"), &triangle("a_b")]).unwrap();
        let text = String::from_utf8(obj).unwrap();
        assert!(text.contains("o part_0001\n"));
        assert!(text.contains("o a_b\n"));
    }

    #[test]
    fn rejects_malformed_attributes() {
        let mut mesh = triangle("bad");
        mesh.normals = vec![[0., 1., 0.]; 2];
        assert!(encode(&[&mesh]).is_err());
        mesh.normals.clear();
        mesh.texcoords = vec![[0., f32::NAN]; 3];
        assert!(encode(&[&mesh]).is_err());
    }
}
