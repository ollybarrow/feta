use super::*;

#[test]
fn disk_summary_counts_packed_geometry_without_mutating_source() {
    let dir = tempfile::tempdir().unwrap();
    let part = json!({"name":"plane","shape":{"type":"mesh",
        "positions":[[0,0,0],[1,0,0],[0,1,0],[0,0,0]],"indices":[0,1,2,3,1,2]}});
    let path = |file: &str| dir.path().join(file);
    let results = exchange(
        false,
        &[
            json!({"op":"put","args":{"part":part}}),
            json!({"op":"export","args":{"path":path("packed.glb")}}),
            json!({"op":"export","args":{"path":path("standard.glb"),"standard":true}}),
            json!({"op":"export","args":{"path":path("editable.json")}}),
            json!({"op":"inspect"}),
        ],
    );
    for (reply, (triangles, vertices)) in results[1..].iter().zip([(1, 3), (2, 4), (2, 4), (2, 4)])
    {
        assert_eq!(reply["result"]["revision"], 1);
        assert_eq!(reply["result"]["triangles"], triangles);
        assert_eq!(reply["result"]["vertices"], vertices);
    }
}

#[test]
fn batch_exports_are_guarded_and_published_together() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("assets");
    let args = json!({"dir":dest,"formats":["3mf","ply","igs","svg"],"ifRevision":1});
    let replies = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", part_args()),
            call(2, "batch", args.clone()),
            call(3, "batch", args),
        ],
    );
    assert_eq!(
        replies[2]["result"]["structuredContent"]["files"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(replies[3]["result"]["isError"], true);
    assert!(dest.join("model.iges").is_file());
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dest.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["revision"], 1);
    assert_eq!(
        manifest["files"],
        replies[2]["result"]["structuredContent"]["files"]
    );
    let bad = tmp.path().join("partial");
    let responses = exchange(
        false,
        &[
            json!({"op":"batch","args":{"dir":bad,"formats":["json","3mf"]}}),
            json!({"op":"batch","args":{"dir":bad,"formats":["igs","iges"]}}),
            json!({"op":"batch","args":{"dir":bad,"formats":["../outside"]}}),
            json!({"op":"batch","args":{"dir":bad,"formats":["json"],"ifRevision":1}}),
        ],
    );
    assert!(responses.iter().all(|r| r["ok"] == false));
    assert!(!bad.exists());
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[test]
fn print_quotes_and_preparation_use_session_copies_with_revision_guards() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plate");
    let part = json!({"part":{"name":"block","shape":{"type":"box","size":[0.01,0.02,0.03]}}});
    let quote = json!({"settings":{"copies":3,"material":"petg","layer_mm":0.2},"ifRevision":1});
    let replies = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", part.clone()),
            call(2, "print", quote.clone()),
            call(3, "print", json!({"dir":dir,"ifRevision":0})),
            call(4, "print", json!({"dir":dir,"ifRevision":1})),
            call(5, "inspect", json!({})),
        ],
    );
    let result = &replies[2]["result"]["structuredContent"];
    assert_eq!(result["layout"]["placements"].as_array().unwrap().len(), 3);
    assert_eq!(result["profile"]["material"], "petg");
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(replies[4]["result"]["structuredContent"]["sliced"], false);
    assert!(dir.join("plate.3mf").is_file());
    assert_eq!(replies[5]["result"]["structuredContent"]["revision"], 1);
    let lines = exchange(
        false,
        &[
            json!({"op":"put","args":part}),
            json!({"op":"print","args":quote}),
            json!({"op":"print","args":{"slice":true}}),
        ],
    );
    assert_eq!(lines[1]["result"], *result);
    assert_eq!(lines[2]["ok"], false);
}
