use super::*;

#[test]
fn versioned_mcp_edits_are_isolated_until_checkout_and_shared_with_json_lines() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("project");
    let body = json!({"name":"case","shape":{"type":"box","size":[1,1,1]}});
    let edit = json!({"dir":dir,"action":"edit","branch":"red","patch":{
    "base":1,"message":"Red case","ops":[
        {"op":"group","id":"shell","role":"cover","members":["case"]},
        {"op":"paint","select":"role:cover","color":"#FD0020"}
    ]}});
    let replies = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", json!({"part":body})),
            call(
                2,
                "history",
                json!({"dir":dir,"action":"init","ifRevision":1}),
            ),
            call(
                3,
                "history",
                json!({"dir":dir,"action":"branch","branch":"red"}),
            ),
            call(4, "history", edit.clone()),
            call(5, "history", edit),
            call(6, "inspect", json!({"name":"case"})),
            call(
                7,
                "history",
                json!({"dir":dir,"action":"checkout","at":"red","ifRevision":0}),
            ),
            call(
                8,
                "history",
                json!({"dir":dir,"action":"checkout","at":"red","ifRevision":1}),
            ),
            call(9, "inspect", json!({"name":"case"})),
            call(10, "history", json!({"dir":dir,"action":"log","at":"red"})),
            call(11, "export", json!({"format":"glb","ifRevision":2})),
        ],
    );
    let result = |i: usize| &replies[i]["result"]["structuredContent"];
    assert_eq!(result(4)["revision"], 2);
    assert_eq!(replies[5]["result"]["isError"], true);
    assert_eq!(result(6)["source"]["color"], Value::Null);
    assert_eq!(result(7)["error"]["code"], "revision_conflict");
    assert_eq!(result(8)["sessionRevision"], 2);
    assert_eq!(result(8)["groups"]["shell"]["role"], "cover");
    assert_eq!(result(9)["source"]["color"], "#FD0020");
    assert_eq!(result(10)["commits"][0]["revision"], 2);
    assert!(result(11)["bytes"].as_u64().unwrap() > 0);

    let replies = exchange(
        false,
        &[
            json!({"op":"history","args":{"dir":dir,"action":"branches"}}),
            json!({"op":"history","args":{"dir":dir,"action":"show","at":"red","select":"@shell"}}),
            json!({"op":"history","args":{"dir":dir,"action":"diff","from":"main","to":"red"}}),
            json!({"op":"history","args":{"dir":dir,"action":"checkout","at":"1"}}),
            json!({"op":"inspect","args":{"name":"case"}}),
        ],
    );
    assert_eq!(replies[0]["result"], json!({"main":1,"red":2}));
    assert_eq!(replies[1]["result"]["parts"], 1);
    assert_eq!(replies[2]["result"]["appearance"], json!(["case"]));
    assert_eq!(replies[3]["result"]["sessionRevision"], 1);
    assert_eq!(replies[4]["result"]["source"]["color"], Value::Null);
}
