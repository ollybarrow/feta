use super::{export_tool, history_tool, plans, schema, tool, FORMATS};
use serde_json::{json, Value};

pub(super) fn full_descriptors() -> Vec<Value> {
    let scene = schema();
    let name = &scene["properties"]["name"];
    let part = &scene["properties"]["parts"]["items"];
    let revision =
        json!({"type":"integer","minimum":0,"description":"Require this current revision."});
    let mut tools=vec![
        tool(
            "load",
            "Replace the whole session with an editable version 1 scene. Use Y up and set unit to m (default), mm, cm or in. For one part use put.",
            json!({"scene":scene,"ifRevision":revision}),
            &["scene"],
        ),
        tool(
            "put",
            r#"Create or replace one named part, Y up, default metres. Example {"part":{"name":"base","unit":"mm","shape":{"type":"box","size":[100,10,60]}}}. Use schema for other shapes."#,
            json!({"part":part,"ifRevision":revision}),
            &["part"],
        ),
        tool(
            "edit",
            "Apply a JSON merge patch to a named part. Set changes.unit for new lengths only. Arrays replace in full. The name is fixed.",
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
    ];
    let mut simulation = plans::animate(&revision);
    simulation["name"] = json!("simulate_motion");
    simulation["description"]=json!("Simulate joints and motion checks on a session copy. Returns measurements and plan. Set includeModel for the passing animation.");
    simulation["inputSchema"]["properties"]["includeModel"] =
        json!({"type":"boolean","default":false});
    tools.push(simulation);
    let mut fits = tools
        .iter()
        .find(|d| d["name"] == "tolerance")
        .unwrap()
        .clone();
    fits["name"] = json!("validate_tolerances");
    fits["description"]=json!("Check worst-case fits and stacks in mm and return the tolerance report. Use tolerance for a compensated scene or files.");
    fits["inputSchema"]["properties"]
        .as_object_mut()
        .unwrap()
        .remove("dir");
    tools.push(fits);
    tools.extend(crate::operations::extra_descriptors());
    tools
}
