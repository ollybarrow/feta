use super::*;
use crate::{glb, model::Mesh};
use base64::{engine::general_purpose::STANDARD, Engine};

fn model(packed: bool) -> Vec<u8> {
    let mut png = vec![];
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[240; 3])
        .unwrap();
    let mut part = Mesh {
        name: "cap".into(),
        color: [0.25, 0.125, 1., 0.5],
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        normals: vec![[0., 0., 1.]; 3],
        texcoords: vec![[0., 0.], [1., 0.], [0., 1.]],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    part.surface.base_color_png = Some(STANDARD.encode(png));
    part.surface.clearcoat = Some(0.6);
    part.surface.double_sided = true;
    let mut body = part.clone();
    body.name = "body".into();
    let encode = if packed { glb::packed } else { glb::standard };
    encode(&[&part, &body]).unwrap()
}

fn looks() -> Value {
    json!({"variants":[
        {"name":"default","changes":[{"parts":["cap"],"color":"#FF0080","metallic":1}]},
        {"name":"Two tone","changes":[{"parts":["cap"],"color":"#FF0080","metallic":1},
                                     {"parts":["body"],"roughness":0.2}]},
        {"name":"Matte","changes":[{"parts":["body"],"roughness":1}]}
    ]})
}

fn material(doc: &Value, mesh: usize) -> &Value {
    let id = idx(&doc["meshes"][mesh]["primitives"][0]["material"]).unwrap();
    &doc["materials"][id]
}

#[test]
fn optional_bindings_keep_binary_textures_alpha_and_unmapped_parts() {
    for packed in [true, false] {
        let base = model(packed);
        let (original, bin) = read(&base).unwrap();
        assert!(list(&base).unwrap().is_empty());
        let asset = apply(base.clone(), &looks()).unwrap();
        assert_eq!(apply(base.clone(), &looks()).unwrap(), asset);
        assert_eq!(list(&asset).unwrap(), ["default", "Two tone", "Matte"]);
        let (doc, stream) = read(&asset).unwrap();
        assert_eq!(stream, bin);
        assert_eq!(doc["extensionsRequired"], original["extensionsRequired"]);
        assert_eq!(material(&doc, 0), material(&original, 0));
        assert_eq!(material(&doc, 1), material(&original, 1));
        let maps = &doc["meshes"][0]["primitives"][0]["extensions"][EXT]["mappings"];
        assert_eq!(maps.as_array().unwrap().len(), 1);
        assert_eq!(maps[0]["variants"], json!([0, 1]));
        let mut expected = material(&original, 0).clone();
        expected["pbrMetallicRoughness"]["baseColorFactor"] = json!([1.0, 0.0, 0.2158605_f32, 0.5]);
        expected["pbrMetallicRoughness"]["metallicFactor"] = json!(1.0);
        for name in list(&asset).unwrap() {
            let output = select(&asset, &name).unwrap();
            let (d, data) = read(&output).unwrap();
            assert_eq!(data, bin);
            for key in [
                "nodes",
                "images",
                "textures",
                "bufferViews",
                "extensionsUsed",
                "extensionsRequired",
            ] {
                assert_eq!(d[key], original[key]);
            }
            assert!(!d.to_string().contains(EXT));
            if name == "Matte" {
                assert_eq!(material(&d, 0), material(&original, 0));
            } else {
                assert_eq!(material(&d, 0), &expected);
            }
            if name == "default" {
                assert_eq!(material(&d, 1), material(&original, 1));
            } else {
                let roughness = if name == "Matte" { 1.0 } else { 0.2 };
                assert_eq!(
                    material(&d, 1)["pbrMetallicRoughness"]["roughnessFactor"],
                    roughness
                );
            }
        }
    }
}

#[test]
fn authoring_rejects_ambiguous_targets_and_invalid_factors() {
    let base = model(false);
    let positional = json!({"variants":[["A",[[["cap"],"#FF0080"]]]]});
    assert!(apply(base.clone(), &positional).is_err());
    for change in [
        json!([["cap"], "#FF0080"]),
        json!({"parts":["body"],"roughness":-0.1}),
        json!({"parts":["body"],"metallic":1.01}),
        json!({"parts":["cap","cap"],"metallic":1}),
        json!({"parts":["cap"],"metallic":1,"roughness":null}),
        json!({"parts":["cap"],"metallic":1,"typo":0}),
        json!({"parts":["cap"]}),
        json!({"parts":[],"metallic":0}),
        json!({"parts":["cap"],"color":"#ABC"}),
        json!({"parts":["missing"],"color":"#008800"}),
    ] {
        let mut plan = looks();
        plan["variants"][0]["changes"][0] = change;
        assert!(apply(base.clone(), &plan).is_err());
    }
    let mut bad = looks();
    bad["variants"][1]["changes"][1]["parts"] = json!(["cap"]);
    assert!(apply(base.clone(), &bad).is_err());
    for name in ["default", "", " a", "x\ny"] {
        let mut plan = looks();
        plan["variants"][1]["name"] = json!(name);
        assert!(apply(base.clone(), &plan).is_err());
    }
}

#[test]
fn bad_mappings_or_truncated_files_cannot_produce_a_selection() {
    let bytes = apply(model(false), &looks()).unwrap();
    for n in [0, 4, 7, 8, 12, 20, bytes.len() - 1] {
        assert!(list(&bytes[..n]).is_err());
    }
    let (doc, bin) = read(&bytes).unwrap();
    for mapping in [
        json!([{"variants":[0,0],"material":0}]),
        json!([{"variants":[0],"material":9999}]),
        json!([{"variants":[3],"material":0}]),
        json!([{"variants":[],"material":0}]),
        json!([]),
    ] {
        let mut modified = doc.clone();
        modified["meshes"][0]["primitives"][0]["extensions"][EXT]["mappings"] = mapping;
        assert!(select(&write(&modified, bin).unwrap(), "Matte").is_err());
    }
}
