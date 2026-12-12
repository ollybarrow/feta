use super::{clean::Field, *};

#[test]
fn protect_cameras_shared_meshes_and_existing_transforms() {
    let doc = json!({"nodes":[{"mesh":0},{"mesh":1,"camera":0},{"mesh":2},{"mesh":2},
        {"mesh":3,"scale":[1,1,1]},{"mesh":4,"children":[0]}]});
    assert_eq!(leaves(&doc, 5).unwrap(), [Some(0), None, None, None, None]);
}

fn panel() -> Geometry {
    let positions = vec![[0.; 4], [0., 1., 0., 0.], [1., 0., 0., 0.]];
    let mut fields = Vec::new();
    for (name, dims) in [("POSITION", 3), ("TEXCOORD_0", 2), ("TEXCOORD_1", 2)] {
        fields.push(Field {
            name: name.into(),
            dims,
            data: positions.clone(),
        });
    }
    Geometry {
        fields,
        indices: vec![0, 1, 2, 1, 2, 0, 2, 1, 0],
    }
}

#[test]
fn blended_faces_keep_their_order_and_multiplicity() {
    let mut g = panel();
    let old = g.indices.clone();
    g.clean(false).unwrap();
    assert_eq!(g.indices, old);
}

#[test]
fn keep_contiguous_uv_channels_for_secondary_maps() {
    let mut g = panel();
    let mut p = json!({"attributes":{"POSITION":0,"TEXCOORD_0":1,"TEXCOORD_1":2}});
    let mat = json!({"occlusionTexture":{"index":0,"texCoord":1}});
    g.trim_uvs(&mut p, &mat);
    assert_eq!(g.fields.len(), 3);
    assert_eq!(p["attributes"]["TEXCOORD_0"], 1);
    g.trim_uvs(&mut p, &json!({"normalTexture":{"index":0}}));
    assert_eq!(g.fields.len(), 2);
    assert_eq!(p["attributes"]["TEXCOORD_0"], 1);
    assert!(p["attributes"].get("TEXCOORD_1").is_none());
}

#[test]
fn keep_positions_is_selective_and_refuses_typos() {
    use crate::model::Mesh;
    use std::io::Write;

    let mesh = |name: &str| Mesh {
        name: name.to_owned(),
        color: [1.; 4],
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        normals: vec![[0., 0., 1.]; 3],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    let mut source = tempfile::NamedTempFile::new().unwrap();
    let input = crate::glb::standard(&[&mesh("decal"), &mesh("panel")]).unwrap();
    source.write_all(&input).unwrap();
    let doc = Document::open(source.path()).unwrap();
    assert!(optimize(&doc, true, &HashSet::from(["missing"]), false).is_err());
    let (packed, _, _) = optimize(&doc, true, &HashSet::from(["decal"]), false).unwrap();
    let mut target = tempfile::NamedTempFile::new().unwrap();
    target.write_all(&packed).unwrap();
    let d = Document::open(target.path()).unwrap();
    let component = |i: usize| {
        let pos = &d.doc["meshes"][i]["primitives"][0]["attributes"]["POSITION"];
        d.doc["accessors"][idx(pos).unwrap()]["componentType"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(component(0), 5126);
    assert_eq!(component(1), 5123);
    assert!(d.doc["nodes"][0].get("scale").is_none());
}
