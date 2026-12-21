mod builtin;
use builtin::full_descriptors;
mod plans;
use super::Mode;
pub(crate) use plans::motion_groups_schema;

use serde_json::{json, Value};

pub fn schema() -> Value {
    serde_json::from_str(include_str!("scene.json")).expect("embedded Feta scene schema")
}

/// Build directly so descriptor providers never re-enter the lazy tool catalogue.
pub(crate) fn motion_schema() -> Value {
    plans::animate(&Value::Null)["inputSchema"]["properties"]["plan"].take()
}

pub(crate) fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut input = json!({"type":"object","additionalProperties":false,"properties":properties});
    if !required.is_empty() {
        input["required"] = json!(required);
    }
    json!({"name":name,"description":description,"inputSchema":input})
}

const FORMATS: &[&str] = &[
    "glb", "json", "step", "stp", "obj", "stl", "3mf", "ply", "usdz", "fbx", "iges", "igs", "dxf",
    "svg", "pdf",
];

fn looks_schema() -> Value {
    let factor = json!({"type":"number","minimum":0,"maximum":1});
    let change = json!({
        "type":"object","additionalProperties":false,"required":["parts"],
        "anyOf":[{"required":["color"]},{"required":["metallic"]},{"required":["roughness"]}],
        "properties":{
            "parts":{"type":"array","minItems":1,"maxItems":512,"uniqueItems":true,
                "description":"Exact part names up to 128 UTF-8 bytes each. Each part may appear once per variant.",
                "items":{"type":"string","minLength":1,"maxLength":128}},
            "color":{"type":"string","pattern":"^#[0-9A-Fa-f]{6}$"},
            "metallic":factor,"roughness":factor
        }
    });
    json!({
        "type":"object","additionalProperties":false,"required":["variants"],
        "description":"GLB only. Embed switchable KHR_materials_variants without changing the default materials or the session. A file path must be new.",
        "properties":{"variants":{"type":"array","minItems":1,"maxItems":32,"items":{
            "type":"object","additionalProperties":false,"required":["name","changes"],
            "properties":{
                "name":{"type":"string","minLength":1,"maxLength":128,"description":"Unique variant name up to 128 UTF-8 bytes."},
                "changes":{"type":"array","minItems":1,"maxItems":512,"items":change}
            }
        }}},
        "examples":[{"variants":[{"name":"Coral","changes":[{"parts":["body"],"color":"#DA4444"}]}]}]
    })
}

fn export_tool(revision: &Value) -> Value {
    let mut descriptor = tool(
        "export",
        "Supply exactly one of format (embedded file) or path (server file). Use GLB with optional looks for switchable material variants or JSON for editable source. Packed GLBs need meshopt and mesh quantization support. Use faceted STEP or IGES, binary STL or 3MF for millimetres. OBJ and PLY use metres. USDZ and FBX are static here. Use animate for FBX motion. DXF gives a 1:1 front view, PDF and SVG give dimensioned sheets.",
        json!({
            "format":{"type":"string","enum":FORMATS},
            "looks":looks_schema(),
            "path":{"type":"string","minLength":1},
            "standard":{"type":"boolean","description":"GLB only. Set true for an uncompressed file compatible with core glTF 2.0 viewers."},
            "ifRevision":revision
        }),
        &[],
    );
    descriptor["inputSchema"]["oneOf"] = json!([{"required":["format"]},{"required":["path"]}]);
    descriptor["inputSchema"]["if"] =
        json!({"anyOf":[{"required":["standard"]},{"required":["looks"]}]});
    descriptor["inputSchema"]["then"] = json!({"properties":{
        "format":{"const":"glb"},"path":{"pattern":r"\.glb$"}
    }});
    descriptor
}

/// Compact discovery keeps all argument names and uses a small schema for
/// nested objects. The same operation validates calls in both modes.
fn compact_input(tool: &mut Value) {
    // Compact clients can ask for the complete schema via tool_schema.
    // Keep top-level argument types, including string alternatives for
    // arguments that also accept a detailed object in the full schema.
    if let Some(text) = tool["description"].as_str() {
        if let Some((first, _)) = text.split_once(". ") {
            tool["description"] = json!(format!("{first}."));
        }
    }
    let input = tool["inputSchema"].as_object_mut().unwrap();
    input.retain(|name, _| {
        matches!(
            name.as_str(),
            "type" | "properties" | "required" | "additionalProperties"
        )
    });
    for field in input["properties"].as_object_mut().unwrap().values_mut() {
        let kind = field["type"].as_str().unwrap_or("string");
        let mut small = json!({"type":kind});
        if let ("array", Some(t)) = (kind, field["items"]["type"].as_str()) {
            small["items"] = json!({"type":t});
        }
        if kind == "string" && field["enum"].as_array().is_some_and(|v| v.len() <= 10) {
            small["enum"] = field["enum"].clone();
        }
        *field = small;
    }
}

pub(super) fn descriptors(mode: Mode, annotations: bool) -> Vec<Value> {
    let mut tools = if mode == Mode::Discover {
        vec![
            descriptor("discover_tools").unwrap().clone(),
            descriptor("check_update").unwrap().clone(),
            tool("call_tool",
                "Run one Feta operation found with discover_tools. Check its schema and effects first. Can change the session, write files or invoke configured workers. Put ifRevision inside arguments.",
                json!({"name":{"type":"string","minLength":1},"arguments":{"type":"object","additionalProperties":true}}),
                &["name","arguments"]),
        ]
    } else {
        catalogue().to_vec()
    };
    if mode != Mode::Full {
        tools.push(tool(
            "tool_schema",
            "Get the full input JSON Schema for a named Feta operation, including examples when available.",
            json!({"name":{"type":"string","minLength":1}}),
            &["name"],
        ));
    }
    if mode == Mode::Compact {
        for descriptor in &mut tools {
            compact_input(descriptor);
        }
    }
    if annotations {
        for descriptor in &mut tools {
            let external = match descriptor["name"].as_str() {
                Some("check_update") => true,
                Some(name) if crate::operations::is_read_only(name) => false,
                _ => continue,
            };
            descriptor["annotations"] = json!({"readOnlyHint":true,"openWorldHint":external});
        }
    }
    tools
}

pub(super) fn input_schema(args: &Value) -> Result<Value, String> {
    let name = args["name"]
        .as_str()
        .filter(|_| args.as_object().is_some_and(|args| args.len() == 1))
        .ok_or("tool_schema requires only a tool name")?;
    descriptor(name)
        .map(|d| d["inputSchema"].clone())
        .ok_or_else(|| format!("unknown tool {name:?}"))
}

pub(crate) fn catalogue() -> &'static [Value] {
    static TOOLS: std::sync::LazyLock<Vec<Value>> = std::sync::LazyLock::new(full_descriptors);
    &TOOLS
}

pub(crate) fn descriptor(name: &str) -> Option<&'static Value> {
    static INDEX: std::sync::LazyLock<std::collections::HashMap<&str, &Value>> =
        std::sync::LazyLock::new(|| {
            catalogue()
                .iter()
                .map(|d| (d["name"].as_str().unwrap(), d))
                .collect()
        });
    INDEX.get(name).copied()
}

fn history_tool(revision: &Value) -> Value {
    let reference = json!({"type":"string","description":"Branch name or decimal revision ID."});
    tool("history",
        "Version a model in a server-side project directory. init saves the current scene. branch creates branch from optional from. edit commits patch to branch. diff compares from and to. merge and restore take branch and from. show/log/checkout take at. Only checkout replaces the live scene. Call it before export. Use branches for current heads.",
        json!({
            "dir":{"type":"string","minLength":1},
            "action":{"type":"string","enum":["init","branch","branches","edit","diff","merge","show","log","restore","checkout"]},
            "branch":{"type":"string","pattern":"^[A-Za-z][A-Za-z0-9_-]{0,63}$"},
            "from":reference, "to":reference,"at":reference,
            "select":{"type":"string","description":"Optional show or merge selector: exact name, prefix*, @group or role:ROLE."},
            "patch":{"type":"object","required":["base","message","ops"],"additionalProperties":false,
                "properties":{"base":{"type":"integer","minimum":1},"message":{"type":"string","minLength":1},
                    "ops":{"type":"array","minItems":1,"items":{"type":"object"},
                    "description":"Ordered ops. group(id,role,members,parent?,locked?), ungroup(id), transform(select,offset?,scale?,pivot?), paint(select,color), put(part), remove(select), rename(name). Each object has an op field."}}},
            "ifRevision":revision
        }),
        &["action","dir"])
}
