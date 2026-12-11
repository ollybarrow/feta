use super::*;

fn part_args() -> Value {
    json!({"part":{"name":"lamp dome","color":"#886633","shape":{"type":"ellipsoid","radii":[1.0,0.3,1.0]}}})
}

#[test]
fn returns_the_export_bytes_in_both_transports() {
    let dir = tempfile::tempdir().unwrap();
    for (format, mime) in [("glb", "model/gltf-binary"), ("json", "application/json")] {
        let path = dir.path().join(format!("reference.{format}"));
        let args = json!({"format":format, "ifRevision":1});
        let replies = exchange(
            true,
            &[
                hello(),
                ready(),
                call(1, "put", part_args()),
                call(2, "export", args.clone()),
                call(3, "export", json!({"path":path, "ifRevision":1})),
            ],
        );
        let expected = std::fs::read(&path).unwrap();
        let returned = &replies[2]["result"];
        let filename = format!("model.{format}");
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

        let lines = [
            json!({"op":"put","args":part_args()}),
            json!({"op":"export","args":args}),
        ];
        let mut result = exchange(false, &lines).pop().unwrap()["result"].take();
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
    let invalid = [
        json!({}),
        json!({"format":"stl"}),
        json!({"format":42}),
        json!({"format":null}),
        json!({"path":path,"format":"glb"}),
    ];
    let mut requests = vec![hello(), ready(), call(1, "put", part_args())];
    for (i, args) in invalid.into_iter().enumerate() {
        requests.push(call(i as u32 + 2, "export", args));
    }
    requests.push(call(9, "export", json!({"format":"glb","ifRevision":0})));
    requests.push(call(10, "inspect", json!({})));
    let replies = exchange(true, &requests);
    for reply in &replies[2..7] {
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(
            reply["result"]["structuredContent"]["error"]["code"],
            "invalid_request"
        );
    }
    assert_eq!(
        replies[7]["result"]["structuredContent"]["error"]["code"],
        "revision_conflict"
    );
    assert_eq!(replies[8]["result"]["structuredContent"]["revision"], 1);
    assert!(!path.exists());
}
