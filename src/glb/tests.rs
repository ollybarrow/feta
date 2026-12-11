use super::encode;
use crate::model::Mesh;
use serde_json::Value;

fn triangle(name: &str) -> Mesh {
    Mesh {
        name: name.into(),
        color: [0.25, 0.125, 1., 1.],
        positions: vec![[-1., 2., 3.], [2., -3., 0.], [4., 0., -1.]],
        normals: vec![[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        indices: vec![1, 0, 2],
    }
}

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn chunks(data: &[u8]) -> (Value, &[u8]) {
    assert_eq!(&data[..4], b"glTF");
    assert_eq!(word(data, 4), 2);
    assert_eq!(word(data, 8) as usize, data.len());
    let json_size = word(data, 12) as usize;
    assert_eq!(json_size % 4, 0);
    assert_eq!(&data[16..20], b"JSON");
    let offset = 20 + json_size;
    let doc: Value = serde_json::from_slice(&data[20..offset]).unwrap();
    assert_eq!(&data[offset + 4..offset + 8], b"BIN\0");
    let payload = &data[offset + 8..];
    assert_eq!(word(data, offset) as usize, payload.len());
    assert_eq!(doc["buffers"][0]["byteLength"], payload.len());
    for view in doc["bufferViews"].as_array().unwrap() {
        let start = view["byteOffset"].as_u64().unwrap();
        assert_eq!(start % 4, 0);
        assert!(start + view["byteLength"].as_u64().unwrap() <= payload.len() as u64);
    }
    (doc, payload)
}

#[test]
fn named_colored_meshes_with_aligned_binary() {
    let body = triangle("body");
    let mut eye = triangle("eye");
    eye.color[3] = 0.5;
    let data = encode(&[&body, &eye]).unwrap();
    let (h, b) = chunks(&data);
    assert_eq!(h["scenes"][0]["nodes"], serde_json::json!([0, 1]));
    for (i, m) in [&body, &eye].into_iter().enumerate() {
        assert_eq!(h["nodes"][i]["name"], m.name);
        assert_eq!(h["meshes"][i]["name"], m.name);
        let prim = &h["meshes"][i]["primitives"][0];
        let mat = &h["materials"][prim["material"].as_u64().unwrap() as usize];
        assert_eq!(
            mat["pbrMetallicRoughness"]["baseColorFactor"],
            serde_json::json!(m.color)
        );
        assert_eq!(mat["alphaMode"].as_str(), (i == 1).then_some("BLEND"));
        for (key, vectors) in [("POSITION", &m.positions), ("NORMAL", &m.normals)] {
            let index = prim["attributes"][key].as_u64().unwrap() as usize;
            let accessor = &h["accessors"][index];
            assert_eq!(accessor["count"], vectors.len());
            assert_eq!(accessor["componentType"], 5126);
            let start = h["bufferViews"][index]["byteOffset"].as_u64().unwrap() as usize;
            for (axis, value) in vectors.iter().flatten().enumerate() {
                assert_eq!(f32::from_bits(word(b, start + axis * 4)), *value);
            }
        }
        let index = prim["indices"].as_u64().unwrap() as usize;
        assert_eq!(h["accessors"][index]["componentType"], 5123);
        let start = h["bufferViews"][index]["byteOffset"].as_u64().unwrap() as usize;
        assert_eq!(&b[start..start + 6], &[1, 0, 0, 0, 2, 0]);
    }
    assert_eq!(
        h["accessors"][0]["min"],
        serde_json::json!([-1.0, -3.0, -1.0])
    );
    assert_eq!(h["accessors"][0]["max"], serde_json::json!([4.0, 2.0, 3.0]));
}

#[test]
fn wide_indices_avoid_reserved_restart_index() {
    let mut mesh = triangle("large");
    mesh.positions.resize(65536, [0.; 3]);
    mesh.normals.resize(65536, [0., 1., 0.]);
    mesh.indices[2] = 65535;
    let data = encode(&[&mesh]).unwrap();
    let (doc, bytes) = chunks(&data);
    assert_eq!(doc["accessors"][2]["componentType"], 5125);
    let offset = doc["bufferViews"][2]["byteOffset"].as_u64().unwrap() as usize;
    assert_eq!(word(bytes, offset + 8), 65535);
}

#[test]
fn malformed_geometry_is_rejected() {
    let mutations: &[fn(&mut Mesh)] = &[
        |m| m.name.clear(),
        |m| m.indices[2] = 3,
        |m| m.indices.truncate(2),
        |m| m.positions[1][0] = f32::NAN,
        |m| m.normals.truncate(2),
        |m| m.normals[0] = [0.; 3],
        |m| m.color[1] = 2.,
    ];
    assert!(encode(&[]).is_err());
    for mutate in mutations {
        let mut mesh = triangle("bad");
        mutate(&mut mesh);
        assert!(encode(&[&mesh]).is_err());
    }
}
