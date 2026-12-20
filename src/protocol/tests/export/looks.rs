use super::*;

fn looks(part: &str) -> Value {
    json!({"variants":[
        {"name":"Coral","changes":[{"parts":[part],"color":"#DA4444","metallic":0.3,"roughness":0.6}]},
        {"name":"Brushed","changes":[{"parts":[part],"metallic":0.9}]}
    ]})
}

fn document(data: &[u8]) -> Value {
    let size = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&data[20..20 + size]).unwrap()
}

#[test]
fn exports_the_same_looks_inline_and_on_disk_without_mutating_the_session() {
    let dir = tempfile::tempdir().unwrap();
    for standard in [false, true] {
        let path = dir.path().join(format!("lamp-{standard}.glb"));
        let plan = looks("lamp dome");
        let inline = json!({"format":"glb","standard":standard,"looks":plan,"ifRevision":1});
        let disk = json!({"path":path,"standard":standard,"looks":plan,"ifRevision":1});
        let mcp = exchange(
            true,
            &[
                hello(),
                ready(),
                call(1, "put", part_args()),
                call(2, "export", inline.clone()),
                call(3, "export", disk.clone()),
            ],
        );
        let bytes = std::fs::read(&path).unwrap();
        let doc = document(&bytes);
        assert_eq!(
            doc["extensions"]["KHR_materials_variants"]["variants"],
            json!([{"name":"Coral"},{"name":"Brushed"}])
        );
        assert_eq!(doc.get("extensionsRequired").is_none(), standard);
        let filename = if standard {
            "model-standard-looks.glb"
        } else {
            "model-looks.glb"
        };
        assert_eq!(
            mcp[2]["result"]["content"][0]["resource"]["uri"],
            format!("feta://exports/1/{filename}")
        );
        let blob = &mcp[2]["result"]["content"][0]["resource"]["blob"];
        assert_eq!(STANDARD.decode(blob.as_str().unwrap()).unwrap(), bytes);
        for result in &mcp[2..] {
            let report = &result["result"]["structuredContent"];
            assert_eq!(report["bytes"], bytes.len());
            assert_eq!(report["variants"], json!(["Coral", "Brushed"]));
        }
        assert_eq!(mcp[3]["result"]["structuredContent"]["path"], json!(path));

        std::fs::remove_file(&path).unwrap();
        let lines = exchange(
            false,
            &[
                json!({"op":"put","args":part_args()}),
                json!({"op":"export","args":disk}),
                json!({"op":"export","args":inline}),
                json!({"op":"export","args":{"format":"json","ifRevision":1}}),
            ],
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let data = |i: usize| {
            STANDARD
                .decode(lines[i]["result"]["dataBase64"].as_str().unwrap())
                .unwrap()
        };
        assert_eq!(data(2), bytes);
        let scene: Value = serde_json::from_slice(&data(3)).unwrap();
        assert_eq!(scene["parts"][0]["color"], "#886633");
    }
}

#[test]
fn rejects_invalid_looks_and_protects_existing_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("lamp.glb");
    let other = dir.path().join("lamp.json");
    std::fs::write(&dest, b"original").unwrap();
    let valid = looks("lamp dome");
    let replies = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", part_args()),
            call(2, "export", json!({"path":dest,"looks":looks("missing")})),
            call(3, "export", json!({"path":other,"looks":valid})),
            call(4, "export", json!({"format":"step","looks":valid})),
            call(5, "export", json!({"format":"glb","looks":{"variants":[]}})),
            call(6, "export", json!({"format":"glb","looks":null})),
            call(7, "export", json!({"path":dest,"looks":valid})),
        ],
    );
    for reply in &replies[2..] {
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(
            reply["result"]["structuredContent"]["error"]["code"],
            "invalid_request"
        );
    }
    let message = &replies[7]["result"]["structuredContent"]["error"]["message"];
    assert!(message
        .as_str()
        .unwrap()
        .contains("choose a new output file"));
    assert_eq!(std::fs::read(&dest).unwrap(), b"original");
    assert!(!other.exists());

    let plain = exchange(
        false,
        &[
            json!({"op":"put","args":part_args()}),
            json!({"op":"export","args":{"path":dest}}),
        ],
    );
    assert_eq!(plain[1]["ok"], true);
    let doc = document(&std::fs::read(dest).unwrap());
    assert!(doc["extensions"].get("KHR_materials_variants").is_none());
}

#[test]
fn finds_export_by_material_variants_and_exposes_a_looks_example() {
    let replies = exchange(
        false,
        &[
            json!({"op":"discover_tools","args":{"query":"material variants","limit":1}}),
            json!({"op":"discover_tools","args":{"name":"export"}}),
        ],
    );
    assert_eq!(replies[0]["result"]["ranked"][0], "export");
    let schema = &replies[1]["result"]["tool"]["inputSchema"]["properties"]["looks"];
    assert_eq!(schema["properties"]["variants"]["maxItems"], 32);
    assert_eq!(schema["examples"][0]["variants"][0]["name"], "Coral");
}
