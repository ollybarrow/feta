use crate::operations::{assist::checks, tool};
use serde_json::{json, Value};
use std::sync::LazyLock;

// Only the 32 pure scene operations. Separate modelling providers, such
// as registration and this recipe, cannot enter the step allowlist.
pub(super) static OPERATIONS: LazyLock<Vec<String>> = LazyLock::new(|| {
    super::super::schema::descriptors()
        .into_iter()
        .map(|d| d["name"].as_str().expect("scene operation name").into())
        .collect()
});

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let mut d=tool("model_recipe",
        "Build a parametric model by chaining scene edits, arrays and named selections without intermediate scene transfers. Read-only. Returns the scene only when all checks pass. Use as a transaction step to apply in one revision.",
        json!({
            "scene":{"type":"object","description":"Initial editable scene, or omit to use the session. Lengths in step arguments use metres."},
            "parameters":{"type":"object","description":"Numeric inputs and derived expressions. Reference $name in the scene, arguments or checks. Escape literal $ with $$."},
            "overrides":{"type":"object","additionalProperties":{"type":"number"},
                "description":"Replace numeric parameter defaults for a variant."},
            "steps":{"type":"array","minItems":1,"maxItems":32,"items":{
                "type":"object","required":["op","args"],"additionalProperties":false,
                "properties":{
                    "op":{"type":"string","enum":&*OPERATIONS},
                    "args":{"type":"object","description":"Arguments from the named tool schema. Omit scene and ifRevision."},
                    "use":{ "type":"string","description":"Name of a saved selection, in place of args.parts."},
                    "saveAs":name,
                    "capture":{"type":"string","enum":["result","added"],"default":"result",
                      "description":"With saveAs, capture surviving selected parts and new names, or only newly added names."}
                }
            }},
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
    }]);
    vec![d]
}
