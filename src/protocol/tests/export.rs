use super::*;

fn part_args() -> Value {
    json!({"part":{"name":"lamp dome","color":"#886633","shape":{"type":"ellipsoid","radii":[1.0,0.3,1.0]}}})
}

#[test]
fn returns_the_export_bytes_in_both_transports() {
    let dir = tempfile::tempdir().unwrap();
    for (format, mime, filename, standard) in [
        ("glb", "model/gltf-binary", "model.glb", None),
        ("glb", "model/gltf-binary", "model.glb", Some(false)),
        ("glb", "model/gltf-binary", "model-standard.glb", Some(true)),
        ("json", "application/json", "model.json", None),
        ("step", "model/step", "model.step", None),
        ("stp", "model/step", "model.step", None),
        ("obj", "model/obj", "model.obj", None),
        ("stl", "model/stl", "model.stl", None),
        ("3mf", "model/3mf", "model.3mf", None),
        ("ply", "application/octet-stream", "model.ply", None),
        ("usdz", "model/vnd.usdz+zip", "model.usdz", None),
        ("fbx", "application/octet-stream", "model.fbx", None),
        ("iges", "model/iges", "model.iges", None),
        ("igs", "model/iges", "model.iges", None),
        ("dxf", "image/vnd.dxf", "model.dxf", None),
        ("svg", "image/svg+xml", "model.svg", None),
        ("pdf", "application/pdf", "model.pdf", None),
    ] {
        let path = dir.path().join(filename);
        let mut args = json!({"format":format, "ifRevision":1});
        let mut disk = json!({"path":path,"ifRevision":1});
        if let Some(flag) = standard {
            args["standard"] = json!(flag);
            disk["standard"] = json!(flag);
        }
        let replies = exchange(
            true,
            &[
                hello(),
                ready(),
                call(1, "put", part_args()),
                call(2, "export", args.clone()),
                call(3, "export", disk.clone()),
            ],
        );
        let expected = std::fs::read(&path).unwrap();
        let returned = &replies[2]["result"];
        if format == "glb" {
            let size = u32::from_le_bytes(expected[12..16].try_into().unwrap()) as usize;
            let doc: Value = serde_json::from_slice(&expected[20..20 + size]).unwrap();
            if standard == Some(true) {
                assert!(doc.get("extensionsRequired").is_none());
            } else {
                assert!(doc["extensionsRequired"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|name| name == "EXT_meshopt_compression"));
            }
        } else if format == "json" {
            let scene: Value = serde_json::from_slice(&expected).unwrap();
            assert_eq!(scene["parts"][0]["name"], "lamp dome");
        } else {
            assert!(!expected.is_empty());
        }
        let metadata =
            json!({"bytes":expected.len(),"filename":filename,"mimeType":mime,"revision":1});
        assert_eq!(returned["structuredContent"], metadata);
        assert_eq!(returned["content"].as_array().unwrap().len(), 1);
        let item = &returned["content"][0];
        assert_eq!(item["type"], "resource");
        let resource = &item["resource"];
        assert_eq!(resource["uri"], format!("feta://exports/1/{filename}"));
        assert_eq!(resource["mimeType"], mime);
        assert_eq!(
            STANDARD.decode(resource["blob"].as_str().unwrap()).unwrap(),
            expected
        );
        assert_eq!(
            replies[3]["result"]["structuredContent"]["path"],
            json!(path)
        );

        std::fs::remove_file(&path).unwrap();
        let lines = [
            json!({"op":"put","args":part_args()}),
            json!({"op":"export","args":disk}),
            json!({"op":"export","args":args}),
        ];
        let mut result = exchange(false, &lines).pop().unwrap()["result"].take();
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        let data = result
            .as_object_mut()
            .unwrap()
            .remove("dataBase64")
            .unwrap();
        assert_eq!(result, metadata);
        assert_eq!(STANDARD.decode(data.as_str().unwrap()).unwrap(), expected);
    }
}

#[test]
fn rejects_invalid_export_modes_and_stale_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("conflict.glb");
    let source = dir.path().join("existing.json");
    std::fs::write(&source, b"preserved").unwrap();
    let invalid = [
        json!({}),
        json!({"format":"unknown"}),
        json!({"format":"step","standard":false}),
        json!({"format":"obj","standard":true}),
        json!({"format":"stl","standard":false}),
        json!({"format":42}),
        json!({"format":null}),
        json!({"path":path,"format":"glb"}),
        json!({"path":source,"standard":true}),
        json!({"format":"json","standard":false}),
        json!({"format":"glb","standard":null}),
        json!({"format":"glb","standard":"true"}),
    ];
    let stale = 2 + invalid.len();
    let mut requests = vec![hello(), ready(), call(1, "put", part_args())];
    for (i, args) in invalid.into_iter().enumerate() {
        requests.push(call(i as u32 + 2, "export", args));
    }
    requests.push(call(
        stale as u32,
        "export",
        json!({"format":"step","ifRevision":0}),
    ));
    requests.push(call(stale as u32 + 1, "inspect", json!({})));
    let replies = exchange(true, &requests);
    for reply in &replies[2..stale] {
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(
            reply["result"]["structuredContent"]["error"]["code"],
            "invalid_request"
        );
    }
    assert_eq!(
        replies[stale]["result"]["structuredContent"]["error"]["code"],
        "revision_conflict"
    );
    assert_eq!(
        replies[stale + 1]["result"]["structuredContent"]["revision"],
        1
    );
    assert!(!path.exists());
    assert_eq!(std::fs::read(source).unwrap(), b"preserved");
}

#[test]
fn schema_describes_export_formats_and_the_standard_glb_option() {
    let replies = exchange(true, &[hello(), ready(), method(1, "tools/list")]);
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    let export = tools.iter().find(|tool| tool["name"] == "export").unwrap();
    let schema = &export["inputSchema"];
    assert_eq!(
        schema["properties"]["format"]["enum"],
        json!([
            "glb", "json", "step", "stp", "obj", "stl", "3mf", "ply", "usdz", "fbx", "iges", "igs",
            "dxf", "svg", "pdf"
        ])
    );
    assert_eq!(schema["properties"]["standard"]["type"], "boolean");
    assert_eq!(schema["if"]["required"], json!(["standard"]));
    assert_eq!(schema["then"]["properties"]["format"]["const"], "glb");
    assert_eq!(schema["then"]["properties"]["path"]["pattern"], r"\.glb$");
}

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
