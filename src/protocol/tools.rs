use serde_json::{json, Value};

pub fn schema() -> Value {
    serde_json::from_str(include_str!("scene.json")).expect("embedded Feta scene schema")
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut input = json!({"type":"object","additionalProperties":false,"properties":properties});
    if !required.is_empty() {
        input["required"] = json!(required);
    }
    json!({"name":name,"description":description,"inputSchema":input})
}

fn export_tool(revision: &Value) -> Value {
    let mut descriptor = tool(
        "export",
        "Return a GLB or editable JSON file in the response with format, or write it on the server with path. Choose one.",
        json!({
            "format":{"type":"string","enum":["glb","json"]},
            "path":{"type":"string","minLength":1},
            "ifRevision":revision
        }),
        &[],
    );
    descriptor["inputSchema"]["oneOf"] = json!([{"required":["format"]},{"required":["path"]}]);
    descriptor
}

pub(super) fn descriptors() -> Vec<Value> {
    let scene = schema();
    let name = &scene["properties"]["name"];
    let part = &scene["properties"]["parts"]["items"];
    let revision =
        json!({"type":"integer","minimum":0,"description":"Require this current revision."});
    vec![
        tool(
            "load",
            "Replace the entire scene.",
            json!({"scene":scene,"ifRevision":revision}),
            &["scene"],
        ),
        tool(
            "put",
            "Create or replace one named part.",
            json!({"part":part,"ifRevision":revision}),
            &["part"],
        ),
        tool(
            "edit",
            "Apply a JSON merge patch to a named part. Arrays replace in full. The name is fixed.",
            json!({"name":name,"changes":{"type":"object"},"ifRevision":revision}),
            &["name", "changes"],
        ),
        tool(
            "remove",
            "Delete a named part.",
            json!({"name":name,"ifRevision":revision}),
            &["name"],
        ),
        tool(
            "inspect",
            "Get scene measurements or one named part's editable source and mesh measurements.",
            json!({"name":name}),
            &[],
        ),
        tool(
            "preview",
            "Render a square PNG view of the current model.",
            json!({
            "view":{"type":"string","enum":["iso","front","side","top"]},
            "size":{"type":"integer","minimum":64,"maximum":768}}),
            &[],
        ),
        export_tool(&revision),
        tool(
            "schema",
            "Get the complete editable scene schema.",
            json!({}),
            &[],
        ),
    ]
}
