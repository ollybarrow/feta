use super::*;
use crate::{
    glb,
    inspect::import,
    model::{generate, parse_color, AlphaMode, Surface},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;

fn png() -> String {
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[128, 128, 255, 255]).unwrap();
    writer.finish().unwrap();
    STANDARD.encode(bytes)
}

fn plate() -> Mesh {
    let mut color = parse_color(Some("#1B7CC4")).unwrap();
    color[3] = 0.8;
    Mesh {
        name: "tile".into(),
        color,
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
        indices: vec![0, 1, 2, 2, 1, 3],
        normals: vec![[0., 0., 1.]; 4],
        colors: vec![
            [1., 0., 0., 1.],
            [0., 1., 0., 1.],
            [0., 0., 1., 1.],
            [1.; 4],
        ],
        texcoords: vec![[0., 0.], [1., 0.], [0., 1.], [1., 1.]],
        surface: Surface {
            keep_positions: false,
            metallic: Some(0.4),
            roughness: Some(0.3),
            opacity: 0.8,
            alpha_mode: Some(AlphaMode::Mask),
            alpha_cutoff: Some(0.35),
            double_sided: true,
            base_color_png: Some(png()),
            metallic_roughness_png: Some(png()),
            normal_png: Some(png()),
            ..Surface::default()
        },
        ..Mesh::default()
    }
}

fn rewrite(change: impl FnOnce(&mut Value)) -> Imported {
    let bytes = glb::standard(&[&plate()]).unwrap();
    let mut doc = Document::from_bytes(bytes.clone()).unwrap().doc;
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    change(&mut doc);
    let modified = glb::container(&serde_json::to_vec(&doc).unwrap(), &bytes[28 + n..]).unwrap();
    import::glb(&modified).unwrap()
}

#[test]
fn recover_pbr_textures_and_per_corner_attributes() {
    let original = plate();
    for bytes in [
        glb::standard(&[&original]).unwrap(),
        glb::packed(&[&original]).unwrap(),
    ] {
        let input = import::glb(&bytes).unwrap();
        let result = parts(&input).unwrap();
        let native = generate(&result[0]).unwrap();
        assert_eq!(native.color, original.color);
        let document = Document::from_bytes(bytes).unwrap();
        let view = idx(&document.doc["images"][0]["bufferView"]).unwrap();
        let texture = STANDARD.encode(document.view(view).unwrap());
        assert_eq!(
            native.surface,
            Surface {
                base_color_png: Some(texture.clone()),
                metallic_roughness_png: Some(texture.clone()),
                normal_png: Some(texture),
                ..original.surface.clone()
            }
        );
        assert_eq!(native.positions, input.meshes[0].positions);
        assert_eq!(native.indices, input.meshes[0].indices);
        assert_eq!(native.tangents.len(), 4);
        for (i, &[x, y, _]) in native.positions.iter().enumerate() {
            let corner = 2 * y.round() as usize + x.round() as usize;
            assert_eq!(native.colors[i], original.colors[corner]);
            assert_eq!(native.texcoords[i], original.texcoords[corner]);
        }
    }
}

#[test]
fn mirrored_instances_reverse_winding_and_transform_normals() {
    let input = rewrite(|d| {
        d["nodes"][0]["scale"] = json!([-2, 1, 0.5]);
        d["nodes"][0]["rotation"] = json!([0, 1, 0, 0]);
    });
    let m = generate(&parts(&input).unwrap()[0]).unwrap();
    assert_eq!(m.normals, vec![[0., 0., -1.]; 4]);
    assert_eq!(m.indices, [0, 2, 1, 2, 3, 1]);
    assert_eq!(m.positions[1], [2., 0., 0.]);
}

#[test]
fn unreferenced_shared_attributes_are_skipped_and_flat_faces_keep_corners() {
    let input = rewrite(|d| {
        let p = &mut d["meshes"][0]["primitives"][0];
        p["attributes"].as_object_mut().unwrap().remove("NORMAL");
        let i = idx(&p["indices"]).unwrap();
        d["accessors"][i]["count"] = json!(3);
        d["accessors"][i]["byteOffset"] = json!(6);
    });
    let m = generate(&parts(&input).unwrap()[0]).unwrap();
    assert_eq!(m.indices, [0, 1, 2]);
    assert_eq!(m.normals, vec![[0., 0., 1.]; 3]);
    assert_eq!(m.texcoords, [[0., 1.], [1., 0.], [1., 1.]]);
    assert_eq!(m.colors[0], [0., 0., 1., 1.]);
}

#[test]
fn refuse_unsupported_shading_and_material_boundaries() {
    let unsupported = rewrite(|d| {
        d["materials"][0]["emissiveFactor"] = json!([0, 1, 0]);
    });
    assert!(parts(&unsupported).unwrap_err().contains("emission"));
    let mixed = rewrite(|d| {
        let mut other = d["meshes"][0]["primitives"][0].clone();
        other.as_object_mut().unwrap().remove("material");
        d["meshes"][0]["primitives"]
            .as_array_mut()
            .unwrap()
            .push(other);
    });
    assert!(parts(&mixed).unwrap_err().contains("separate primitives"));
}
