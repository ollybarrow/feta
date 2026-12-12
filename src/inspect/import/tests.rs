use super::*;
use crate::{
    animation::{self, Key, Track},
    glb as export,
};

fn model() -> Mesh {
    Mesh {
        name: "plate".into(),
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
        normals: vec![[0., 0., 1.]; 4],
        indices: vec![0, 1, 2, 1, 3, 2],
        color: [1.; 4],
        ..Default::default()
    }
}
fn rewrite(input: &[u8], f: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut d = Document::from_bytes(input.to_vec()).unwrap().doc;
    let b = payload(input, &d).unwrap();
    f(&mut d);
    export::container(&serde_json::to_vec(&d).unwrap(), b).unwrap()
}
fn clip(model: &Imported) -> Vec<u8> {
    let key = Key {
        offset: [0.; 3],
        rotation: [0., 0., 0., 1.],
        scale: [1.; 3],
    };
    let track = Track {
        name: "slide".into(),
        parent: None,
        pivot: [0.; 3],
        basis: key.rotation,
        nodes: vec![model.meshes[0].name.clone()],
        keys: vec![
            key,
            Key {
                offset: [0., 1., 0.],
                ..key
            },
        ],
    };
    animation::encode(&model.base, "test", &[0., 1.], &[track]).unwrap()
}
#[test]
fn static_feta_streams_and_leaf_transforms_are_kept() {
    let plate = model();
    for bytes in [
        export::packed(&[&plate]).unwrap(),
        export::standard(&[&plate]).unwrap(),
    ] {
        let flat = glb(&bytes).unwrap();
        let raw = Document::from_bytes(bytes.clone()).unwrap().doc;
        let d = Document::from_bytes(flat.base.clone()).unwrap().doc;
        assert_eq!(payload(&bytes, &raw), payload(&flat.base, &d));
        assert_eq!(raw, d);
        assert_eq!(flat.meshes[0].name, "plate");
        assert_eq!(flat.meshes[0].indices.len(), 6);
        let animated = clip(&flat);
        assert!(glb(&animated).is_err());
        let pose = animation::pose(&animated, 1.).unwrap();
        let measured = glb(&pose).unwrap();
        for (a, b) in flat.meshes[0]
            .positions
            .iter()
            .zip(&measured.meshes[0].positions)
        {
            assert!((b[1] - a[1] - 1.).abs() < 1e-5);
        }
    }
}

#[test]
fn nested_matrices_duplicate_nodes_and_reused_mesh_instances() {
    let bytes = rewrite(&export::standard(&[&model()]).unwrap(), |d| {
        d["meshes"][0].as_object_mut().unwrap().remove("name");
        d["scene"] = json!(1);
        d["scenes"] = json!([{"nodes":[3]},{"nodes":[0,3,4]}]);
        d["nodes"] = json!([
          {"matrix":[0,1,0,0,-1,0,0,0,0,0,1,0,4,5,6,1],"children":[1]},
          {"translation":[2,0,0],"mesh":0,"name":"part_0001","children":[2]},
          {"scale":[2,1,1],"mesh":0},
          {"name":"part_0001","mesh":0},
          {"name":"part_0002","mesh":0}
        ]);
    });
    let flat = glb(&bytes).unwrap();
    let names = flat
        .meshes
        .iter()
        .map(|m| m.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, ["part_0001", "part_0003", "part_0004", "part_0002"]);
    assert_eq!(flat.meshes[0].positions[1], [4., 8., 6.]);
    assert_eq!(flat.meshes[1].positions[1], [4., 9., 6.]);
    let doc = Document::from_bytes(flat.base.clone()).unwrap().doc;
    assert_eq!(doc["scenes"], json!([{"nodes":[0,1,2,3]}]));
    for n in doc["nodes"].as_array().unwrap() {
        assert!(n.get("children").is_none());
        assert_eq!(n["mesh"], 0);
    }
    let sampled = glb(&animation::pose(&clip(&flat), 1.).unwrap()).unwrap();
    assert_eq!(sampled.meshes[0].positions[1], [4., 9., 6.]);
    assert_eq!(sampled.meshes[1].positions[1], [4., 9., 6.]);
    assert_eq!(sampled.meshes[2].positions[1], [1., 0., 0.]);
}

#[test]
fn nonindexed_fan_and_strip_append_with_per_primitive_bases() {
    let bytes = rewrite(&export::standard(&[&model()]).unwrap(), |d| {
        d.as_object_mut().unwrap().remove("scene");
        let mut fan = d["meshes"][0]["primitives"][0].clone();
        fan.as_object_mut().unwrap().remove("indices");
        fan["mode"] = json!(6);
        let mut strip = fan.clone();
        strip["mode"] = json!(5);
        d["meshes"][0]["primitives"] = json!([fan, strip]);
    });
    let flat = glb(&bytes).unwrap();
    assert_eq!(flat.meshes[0].indices, [0, 1, 2, 0, 2, 3, 4, 5, 6, 6, 5, 7]);
    assert_eq!(flat.meshes[0].positions.len(), 8);
}
#[test]
fn bad_inputs_are_rejected_without_accessing_external_content() {
    let bytes = export::standard(&[&model()]).unwrap();
    for (path, value) in [
        ("/nodes/0/children", json!([0])),
        ("/nodes/0/mesh", json!(999)),
        ("/nodes/0/rotation", json!([0, 0, 0, 3])),
        ("/nodes/0/skin", json!(0)),
        ("/nodes/0/matrix", json!([0, 0, 0, 0])),
        ("/meshes/0/primitives/0/mode", json!(1)),
        ("/meshes/0/primitives/0/indices", json!(0)),
        ("/accessors/0/count", json!(u64::MAX)),
        ("/images", json!([{"uri":"file:///texture.png"}])),
        ("/buffers/0/uri", json!("https://example.com/data.bin")),
    ] {
        let invalid = rewrite(&bytes, |d| {
            let (root, key) = path.rsplit_once('/').unwrap();
            d.pointer_mut(root).unwrap()[key] = value;
        });
        assert!(glb(&invalid).is_err(), "{path}");
    }
    for cut in [0, 12, 20, bytes.len() - 1] {
        assert!(glb(&bytes[..cut]).is_err());
    }
}

#[test]
fn synthetic_names_cannot_displace_labels_or_inherit_hidden_transforms() {
    let bytes = rewrite(&export::standard(&[&model()]).unwrap(), |d| {
        d["nodes"] = json!([{"mesh":0},{"mesh":0,"name":"plate"}]);
        d["scenes"][0]["nodes"] = json!([0, 1]);
    });
    let flat = glb(&bytes).unwrap();
    assert_eq!(flat.meshes[0].name, "part_0001");
    assert_eq!(flat.meshes[1].name, "plate");
    let sheared = rewrite(&bytes, |d| {
        let q = std::f64::consts::FRAC_PI_8;
        d["nodes"] =
            json!([{"children":[1],"scale":[1,2,1]},{"mesh":0,"rotation":[0,0,q.sin(),q.cos()]}]);
        d["scenes"][0]["nodes"] = json!([0]);
    });
    assert!(glb(&sheared).err().unwrap().contains("shear"));
}
