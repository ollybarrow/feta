use super::generators;
use crate::operations::{assist::checks, tool};
use serde_json::{json, Value};
use std::sync::LazyLock;

// The descriptor and step validator share the same closed list.
pub(super) static OPERATIONS: LazyLock<Vec<String>> = LazyLock::new(|| {
    super::super::schema::descriptors()
        .into_iter()
        .map(|d| d["name"].as_str().expect("scene operation name").into())
        .chain(generators::TOOLS.iter().map(|(name, _)| name.to_string()))
        .collect()
});

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let mut d=tool("model_recipe",
        "Build a parametric model with extrude_profile, revolve_profile, sweep_tube, fit_surface, fit_surface_views, fit_surface_sections, fit_solid_sections and scene edits. Fit one dimension or jointly fit 2 to 4 dimensions to registered XYZ samples with fit. Protect approved parts with lockParts. Read-only. Returns the scene only when all checks pass. Use as a transaction step to apply in one revision.",
        json!({
            "scene":{"type":"object","description":"Initial editable scene, or omit to use the session. Scene edits use metres. Generators use their own tool units."},
            "lockParts":{"type":"array","minItems":1,"maxItems":512,"uniqueItems":true,"items":name,
                "description":"Exact names from the initial scene. Every step must preserve these parts and their finishes."},
            "parameters":{"type":"object","description":"Numeric inputs and derived expressions. Reference $name in the scene, arguments or checks. Escape literal $ with $$."},
            "overrides":{"type":"object","additionalProperties":{"type":"number"},
                "description":"Replace numeric parameter defaults for a variant."},
            "steps":{"type":"array","minItems":1,"maxItems":32,"items":{
                "type":"object","required":["op","args"],"additionalProperties":false,
                "properties":{
                    "op":{"type":"string","enum":&*OPERATIONS},
                    "args":{"type":"object","description":"Arguments from the named tool schema. Omit scene and ifRevision."},
                    "use":{ "type":"string","description":"Name of a saved selection, in place of args.parts."},
                    "replace":{"type":"boolean",
                        "description":"Generators only. Require an existing part with the same name and preserve its finish. Omit to create a new name."},
                    "saveAs":name,
                    "capture":{"type":"string","enum":["result","added"],"default":"result",
                      "description":"With saveAs, capture the generated part or surviving selection plus new names. Use added for new names only."}
                }
            }},
            "fit":super::calibration::schema(),
            "checks":checks::schema()
        }),&["steps"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Cooling fins","unit":"mm","parts":[
            {"name":"fin","shape":{"type":"box","size":[2,20,40]}}]},
        "parameters":{"count":4,"pitchMm":8},
        "steps":[
            {"op":"scene_linear_array","args":{"parts":["fin"],"step":[{"$div":["$pitchMm",1000]},0,0],"count":"$count"},"saveAs":"fins"},
            {"op":"scene_material","use":"fins","args":{"material":{"metallic":0.7},"color":"#50B6B0"}}
        ],
        "checks":[{"id":"height","tool":"check_scale","args":{"unit":"mm","part":"fin","expectedSize":[2,20,40],"tolerance":0.01}}]
    },{
        "parameters":{"radius":12},
        "steps":[
            {"op":"extrude_profile","saveAs":"base","args":{"name":"foot","distance_mm":4,
                "profile":{"type":"circle","radius_mm":"$radius"}}},
            {"op":"scene_material","use":"base","args":{"material":{"metallic":0.5},"color":"#50B6B0"}}
        ]
    }]);
    vec![d]
}
