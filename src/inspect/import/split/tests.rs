use super::*;
use crate::{glb as export, model::Mesh};
fn assembly() -> Mesh {
    Mesh {
        name: "pair".into(),
        color: [1.; 4],
        positions: vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [-0., 1., 0.],
            [4., 0., 0.],
            [5., 0., 0.],
            [4., 1., 0.],
        ],
        normals: vec![[0., 0., 1.]; 9],
        texcoords: vec![
            [0., 0.],
            [1., 0.],
            [0., 1.],
            [0., 0.],
            [0., 1.],
            [1., 1.],
            [0., 0.],
            [1., 0.],
            [0., 1.],
        ],
        indices: (0..9).collect(),
        ..Default::default()
    }
}
#[test]
fn split_welds_seams_for_connectivity_only_and_keeps_bound_streams() {
    let src = assembly();
    for bytes in [
        export::standard(&[&src]).unwrap(),
        export::packed(&[&src]).unwrap(),
    ] {
        let input = glb(&bytes).unwrap();
        let active = split(input).unwrap();
        assert_eq!(active.meshes.len(), 2);
        let before = Document::from_bytes(bytes.clone()).unwrap().doc;
        let after = Document::from_bytes(active.base.clone()).unwrap().doc;
        assert!(payload(&active.base, &after)
            .unwrap()
            .starts_with(payload(&bytes, &before).unwrap()));
        assert_eq!(before["materials"], after["materials"]);
        for new in after["meshes"].as_array().unwrap() {
            let old = &before["meshes"][0]["primitives"][0];
            let p = &new["primitives"][0];
            assert_eq!(old["attributes"], p["attributes"]);
            assert_eq!(old["material"], p["material"]);
        }
        let [left, right] = active.meshes.as_slice() else {
            unreachable!()
        };
        assert_eq!(left.name, "pair");
        assert_eq!(right.name, "pair.island_2");
        assert_eq!(left.indices.len(), 6);
        assert_eq!(left.positions.len(), 6);
        assert_eq!(right.indices.len(), 3);
        assert_eq!(right.positions.len(), 3);
        assert!(left.positions.iter().all(|p| p[0] < 2.));
        assert!(right.positions.iter().all(|p| p[0] > 3.));
        let again = split(glb(&active.base).unwrap()).unwrap();
        assert_eq!(again.base, active.base);
        for (m, n) in active.meshes.iter().zip(again.meshes) {
            assert_eq!(m.positions, n.positions);
            assert_eq!(m.indices, n.indices);
        }
    }
}
#[test]
fn shared_nonindexed_mesh_is_partitioned_only_once_and_names_are_unique() {
    let bytes = export::standard(&[&assembly()]).unwrap();
    let mut doc = Document::from_bytes(bytes.clone()).unwrap().doc;
    doc["meshes"][0]["primitives"][0]
        .as_object_mut()
        .unwrap()
        .remove("indices");
    doc["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"pair.island_2","mesh":0,"translation":[10,0,0]}));
    doc["scenes"][0]["nodes"] = json!([0, 1]);
    let raw = export::container(
        &serde_json::to_vec(&doc).unwrap(),
        payload(&bytes, &doc).unwrap(),
    )
    .unwrap();
    let split = split(glb(&raw).unwrap()).unwrap();
    let names = split
        .meshes
        .iter()
        .map(|m| m.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "pair",
            "pair.island_3",
            "pair.island_2",
            "pair.island_2.island_2"
        ]
    );
    assert!(split.meshes[3].positions.iter().all(|p| p[0] >= 14.));
    let d = Document::from_bytes(split.base).unwrap();
    assert_eq!(d.doc["meshes"].as_array().unwrap().len(), 2);
}
