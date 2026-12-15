mod plans;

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

const FORMATS: &[&str] = &[
    "glb", "json", "step", "stp", "obj", "stl", "3mf", "ply", "usdz", "fbx", "iges", "igs", "dxf",
    "svg", "pdf",
];

fn export_tool(revision: &Value) -> Value {
    let mut descriptor = tool(
        "export",
        "Supply exactly one of format (embedded file) or path (server file). Use GLB for materials or JSON for editable source. Packed GLBs need meshopt and mesh quantization support. Use faceted STEP or IGES, binary STL or 3MF for millimetres. OBJ and PLY use metres. USDZ and FBX are static here. Use animate for FBX motion. DXF gives a 1:1 front view, PDF and SVG give dimensioned sheets.",
        json!({
            "format":{"type":"string","enum":FORMATS},
            "path":{"type":"string","minLength":1},
            "standard":{"type":"boolean","description":"GLB only. Set true for an uncompressed file compatible with core glTF 2.0 viewers."},
            "ifRevision":revision
        }),
        &[],
    );
    descriptor["inputSchema"]["oneOf"] = json!([{"required":["format"]},{"required":["path"]}]);
    descriptor["inputSchema"]["if"] = json!({"required":["standard"]});
    descriptor["inputSchema"]["then"] = json!({"properties":{
        "format":{"const":"glb"},"path":{"pattern":r"\.glb$"}
    }});
    descriptor
}

/// Compact discovery keeps all argument names and uses a small schema for
/// nested objects. The same operation validates calls in both modes.
fn compact_input(tool: &mut Value) {
    let input = tool["inputSchema"].as_object_mut().unwrap();
    for key in ["oneOf", "if", "then"] {
        input.remove(key);
    }
    for (name, field) in input["properties"].as_object_mut().unwrap() {
        if field["type"] == "object"
            && (field.get("properties").is_some() || field["additionalProperties"].is_object())
        {
            let mut hint = String::new();
            if let Some(description) = field["description"].as_str() {
                hint.push_str(description);
                hint.push(' ');
            }
            let required: Vec<_> = field["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !required.is_empty() {
                hint.push_str(&format!("Requires {}. ", required.join(", ")));
            }
            if let Some(properties) = field["properties"].as_object() {
                let optional: Vec<_> = properties
                    .keys()
                    .map(String::as_str)
                    .filter(|key| !required.contains(key))
                    .collect();
                if !optional.is_empty() {
                    hint.push_str(&format!(
                        "Optional fields include {}. ",
                        optional.join(", ")
                    ));
                }
            }
            if field["properties"]["version"]["const"] == 1 {
                hint.push_str("Set version to 1. ");
            }
            if name == "overrides" {
                hint.push_str("Values must be numbers.");
            }
            *field = json!({"type":"object","description":hint.trim_end()});
        } else if field.get("enum").is_some() && field.get("type").is_none() {
            field["type"] = json!("string");
        }
    }
}

pub(super) fn descriptors(compact: bool, annotations: bool) -> Vec<Value> {
    let mut tools = full_descriptors();
    if compact {
        let names: Vec<_> = tools.iter().map(|d| d["name"].clone()).collect();
        tools.push(tool(
            "tool_schema",
            "Get the full input JSON Schema for a named tool when the compact fields are insufficient.",
            json!({"name":{"type":"string","enum":names}}),
            &["name"],
        ));
        for descriptor in &mut tools {
            compact_input(descriptor);
        }
    }
    if annotations {
        for descriptor in &mut tools {
            let external = match descriptor["name"].as_str() {
                Some("check_update") => true,
                Some(
                    "schema" | "tool_schema" | "inspect" | "preview" | "reverse" | "understand"
                    | "parametric" | "animate",
                ) => false,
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
    full_descriptors()
        .into_iter()
        .find(|d| d["name"] == name)
        .map(|mut d| d["inputSchema"].take())
        .ok_or_else(|| format!("unknown tool {name:?}"))
}

fn full_descriptors() -> Vec<Value> {
    let scene = schema();
    let name = &scene["properties"]["name"];
    let part = &scene["properties"]["parts"]["items"];
    let revision =
        json!({"type":"integer","minimum":0,"description":"Require this current revision."});
    vec![
        tool(
            "load",
            "Replace the whole session with an editable version 1 scene. Use metres and Y up. For one part use put.",
            json!({"scene":scene,"ifRevision":revision}),
            &["scene"],
        ),
        tool(
            "put",
            r#"Create or replace one named part in metres, Y up. Example {"part":{"name":"base","shape":{"type":"box","size":[0.1,0.01,0.06]}}}. Use schema for other shapes."#,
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
            "Omit name to see scene measurements and the current revision. Supply a part name for its editable source and mesh measurements.",
            json!({"name":name}),
            &[],
        ),
        tool(
            "preview",
            "Render a square preview or a 4K studio PNG. Use transparent for RGBA or background for a solid #RRGGBB color. Set studio for ray tracing the Packed export.",
            json!({
            "view":{"type":"string","enum":["iso","front","side","top"]},
            "size":{"type":"integer","minimum":64,"maximum":768},
            "resolution":{"type":"string","enum":["4k"],"description":"Render at 3840x2160 with CPU studio lighting. Omit size. A full frame can take several minutes."},
            "studio":{"type":"boolean","default":false},
            "background":{"type":"string","pattern":"^(studio|transparent|#[0-9A-Fa-f]{6})$","description":"Choose studio, transparent or an sRGB hex color."},
            "transparent":{"type":"boolean","default":false,"description":"Shorthand for background transparent. Omit background when true."},
            "keepShadow":{"type":"boolean","default":false,"description":"Keep the ground shadow in a transparent studio preview."},
            "samples":{"type":"integer","minimum":1,"maximum":32,"description":"Studio only"},
            "exposure":{"type":"number","minimum":-20,"maximum":20,"description":"Studio only, in EV"}}),
            &[],
        ),
        export_tool(&revision),
        tool(
            "batch",
            "Export one revision into a new server directory with a manifest. Choose distinct formats.",
            json!({"dir":{"type":"string","minLength":1},
            "formats":{"type":"array","uniqueItems":true,"minItems":1,"items":{"type":"string","enum":FORMATS}},
            "ifRevision":revision}),
            &["dir","formats"],
        ),
        tool(
            "assembly",
            "Solve directed mates on a session copy and optionally produce an exploded view. Returns the scene and report. Supply dir for a new output directory instead. Use mm. See docs/assembly.md.",
            json!({"dir":{"type":"string","minLength":1},"ifRevision":revision,
                "plan":{"type":"object","required":["version","mates"],"additionalProperties":false,
                    "properties":{"version":{"const":1},"mates":{"type":"array","items":{"type":"object","required":["type","target","reference"]}},"groups":{"type":"object"},"tolerance_mm":{"type":"number"},"explode_mm":{"type":"object"}}}}),
            &["plan"],
        ),
        tool(
            "electronics",
            "Design and check a rectangular two-layer PCB on a session copy. Returns the scene and report. Supply dir for a new output directory instead. Use mm. See docs/electronics.md.",
            json!({"dir":{"type":"string","minLength":1},"ifRevision":revision,
                "plan":{"type":"object","required":["version","name","size_mm","components"],"additionalProperties":false,
                    "properties":{"version":{"const":1},"name":name,"size_mm":{"type":"array","minItems":2,"maxItems":2},"thickness_mm":{"type":"number"},"components":{"type":"array","items":{"type":"object","required":["reference","value","footprint","at_mm"]}},"holes":{"type":"array"},"traces":{"type":"array"},"clearance_mm":{"type":"number"},"edge_clearance_mm":{"type":"number"}}}}),
            &["plan"],
        ),
        tool(
            "tolerance",
            "Measure worst-case fits and stacks and compensate a session copy. Returns the scene and report. Supply dir for a new output directory instead. Use mm. See docs/tolerance.md.",
            json!({"dir":{"type":"string","minLength":1},"ifRevision":revision,
                "plan":{"type":"object","required":["version","dimensions"],"additionalProperties":false,
                    "properties":{"version":{"const":1},"dimensions":{"type":"object"},"fits":{"type":"array"},"stacks":{"type":"array"},"adjustments":{"type":"array"}}}}),
            &["plan"],
        ),
        tool(
            "wiring",
            "Route a harness on a copy of the session. Returns the scene, pinout, measurements and warnings. Supply dir to write a complete wiring package instead. See docs/wiring.md.",
            json!({"dir":{"type":"string","minLength":1},"ifRevision":revision,
                "plan":{"type":"object","required":["version","name","connectors"],"additionalProperties":false,
                    "properties":{"version":{"const":1},"name":name,
                        "auto_route":{"type":"boolean","description":"Try automatic detours around parts and earlier wires."},
                        "trays":{"type":"array","maxItems":128,"items":{"type":"object","required":["name","start_mm","end_mm","width_mm","height_mm","wall_mm"]}},
                        "connectors":{"type":"array","minItems":1,"maxItems":128,
                            "description":"name, kind (plug/socket/header/terminal/splice/anchor), at_mm, exit, pins (1..32 or labels). Optional up, part, pitch_mm, rows, color, pin_nets.",
                            "items":{"type":"object","required":["name","kind","at_mm","exit","pins"]}},
                        "wires":{"type":"array","maxItems":256,
                            "description":"Use connector.pin for from and to. Optional net, color, awg, diameter_mm, via_mm, auto_route, sleeve, bend_mm, lead_mm, slack_percent, allowance_mm.",
                            "items":{"type":"object","required":["name","from","to"]}},
                        "ties":{"type":"array","maxItems":128,"items":{"type":"object","required":["name","wires","at"]}},
                        "clearance_mm":{"type":"number"},"slack_percent":{"type":"number"},"allowance_mm":{"type":"number"}
                    }}}),
            &["plan"],
        ),
        tool(
            "print",
            "Estimate a 3D print on a session copy. Supply a new server directory for a positioned plate, layer preview, reports and slicer settings. Never starts a slicer or controls a printer.",
            json!({"dir":{"type":"string","minLength":1},"ifRevision":revision,
                "settings":{"type":"object","description":"Optional printer profile fields from docs/printing.md. Units are mm.",
                "properties":{
                   "preset":{"enum":["standard","draft","fine","strong","resin"]},
                   "material":{"enum":["pla","petg","abs","asa","nylon","tpu","resin"]},
                   "bed_mm":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                   "parts":{"type":"array","items":{"type":"string"}},
                   "orientation":{"enum":["auto","keep","+x","-x","+y","-y","+z","-z"]},
                   "copies":{"type":"integer","minimum":1,"maximum":512},"scale":{"type":"number"},
                   "layer_mm":{"type":"number"},"nozzle_mm":{"type":"number"},
                   "infill_percent":{"type":"number","minimum":0,"maximum":100},
                   "supports":{"enum":["none","bed","everywhere"]},
                   "separate":{"type":"boolean"},"repair":{"type":"boolean"}
                }}
            }), &[],
        ),
        history_tool(&revision),
        plans::parametric(&revision),
        plans::animate(&revision),
        tool(
            "reverse",
            "Recover an editable Feta scene from a static GLB. Includes parameter bindings, groups and a per-part fit report. Leaves the session unchanged. Load the returned scene to adopt it.",
            json!({"ifRevision":revision,
                "glbBase64":{"type":"string","minLength":1,"contentEncoding":"base64","contentMediaType":"model/gltf-binary"},
                "split":{"type":"boolean","default":false,"description":"Split disconnected islands before fitting."},
                "toleranceMm":{"type":"number","exclusiveMinimum":0,"default":crate::reverse::DEFAULT_MM}
            }), &["glbBase64"],
        ),
        tool(
            "understand",
            "Infer mechanical assemblies and propose a rig from a static GLB or the current scene. No session changes. Inspect assembly and plan. When evidence is insufficient, plan is null. Set animate to test and return an embedded GLB for accepted motion.",
            json!({"ifRevision":revision,
                "glbBase64":{"type":"string","minLength":1,"contentEncoding":"base64",
                    "contentMediaType":"model/gltf-binary",
                    "description":"Optional self-contained GLB bytes. Keep the entire JSON request under 8 MiB. Omit for current session geometry."},
                "animate":{"type":"boolean","default":false,
                    "description":"Run native motion checks and any inferred repairs before producing an animated GLB."}
            }),
            &[],
        ),
        tool(
            "schema",
            "Get the full editable scene schema, including shape variants and material properties.",
            json!({}),
            &[],
        ),
        tool(
            "check_update",
            "Check GitHub for a newer Feta version. Call once per new Feta chat on persistent connections and report available updates. No installation or scene changes.",
            json!({}),
            &[],
        ),
    ]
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
