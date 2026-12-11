use super::*;
use crate::operations;

fn part(name: &str) -> Part {
    serde_json::from_value(json!({"name":name,"shape":{"type":"box","size":[2,3,4]}})).unwrap()
}

#[test]
fn successive_edits_preserve_geometry_cache_and_order() {
    let mut s = Session::default();
    for name in ["hull", "fin", "deck"] {
        s.put(part(name)).unwrap();
    }
    let hull = s.meshes()[0].positions.as_ptr();
    let fin = s.meshes()[1].positions.as_ptr();
    s.edit("fin", json!({"shape":{"size":[3,4,5]}})).unwrap();
    assert_ne!(s.meshes()[1].positions.as_ptr(), fin);
    s.edit("hull", json!({"color":"#00BBFF"})).unwrap();
    assert_eq!(s.meshes()[0].positions.as_ptr(), hull);
    s.remove("fin").unwrap();
    s.edit("deck", json!({"color":"#010203"})).unwrap();
    assert_eq!(s.meshes()[1].name, "deck");
}

#[test]
fn failed_changes_are_atomic_and_revision_is_guarded() {
    let mut s = Session::default();
    s.put(part("hull")).unwrap();
    let original = s.inspect(Some("hull")).unwrap();
    for changes in [
        json!({"shape":{"size":[1,0,3]}}),
        json!({"name":"fin"}),
        json!({"bad":null}),
        json!({"color":""}),
    ] {
        assert!(s.edit("hull", changes).is_err());
    }
    assert!(s
        .load(Scene {
            version: 1,
            name: "bad".into(),
            parts: vec![part("a"), part("a")]
        })
        .is_err());
    let err = operations::run(&mut s, "remove", json!({"name":"hull","ifRevision":0})).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
    assert_eq!(s.inspect(Some("hull")).unwrap(), original);
}

#[test]
fn original_examples_rebuild_with_the_same_counts() {
    for (data, parts, vertices, triangles) in [
        (
            include_str!("../../examples/submarine.json"),
            38,
            2854,
            4636,
        ),
        (
            include_str!("../../examples/tortoise-observatory.json"),
            471,
            49134,
            72296,
        ),
    ] {
        let mut s = Session::default();
        s.load(serde_json::from_str(data).unwrap()).unwrap();
        let summary = s.summary();
        assert_eq!(
            (
                summary["parts"].as_u64(),
                summary["vertices"].as_u64(),
                summary["triangles"].as_u64()
            ),
            (Some(parts), Some(vertices), Some(triangles))
        );
    }
}
