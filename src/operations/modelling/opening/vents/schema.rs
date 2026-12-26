use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut spec=tool("scene_fit_vents",
        "Fit round-ended ventilation slots to one panel for a minimum NEW open area. Preserve existing holes. Avoid named components in projection. Verify open area and webs on native and Packed meshes. Geometry only, no thermal rating. Returns an editable scene without changing the session.",
        json!({"scene":scene,
            "parts":{"type":"array","items":name,"minItems":1,"maxItems":1,
                "description":"One profile extrusion or box with a unique thin axis. Tries both slot directions automatically."},
            "avoidParts":{"type":"array","items":name,"maxItems":32,"uniqueItems":true,
                "description":"Exact names to project through the panel, for example a hollow rim, posts or a cable track. Omitted components are not obstacles."},
            "minOpenAreaMm2":{"type":"number","exclusiveMinimum":0,
                "description":"Minimum added through area in square mm, excluding the panel's original cuts."},
            "minWebMm":{"type":"number","minimum":0.1,"maximum":100,
                "description":"Minimum material between new vents and other vents, panel edges, holes and named shadows."},
            "slotWidthMm":{"type":"number","minimum":0.2,"maximum":100},
            "maxSlotLengthMm":{"type":"number","exclusiveMinimum":0,
                "description":"Maximum end-to-end length. Defaults to 16 times slot width. At least twice slot width."},
            "previousSlots":{"type":"array","minItems":1,"maxItems":128,
                "description":"For an in-place refit only, copy vents.slots from the preceding result. Must exactly match the trailing slot contours in local metres.",
                "items":{"type":"object","additionalProperties":false,"required":["type","center","length","width","angle_deg"],
                    "properties":{"type":{"type":"string","enum":["slot"]},"center":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},
                    "length":{"type":"number"},"width":{"type":"number"},"angle_deg":{"type":"number"}}}}
        }),&["parts","minOpenAreaMm2","slotWidthMm","minWebMm"]);
    spec["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"unit":"mm","name":"Receiver","parts":[
            {"name":"Back","shape":{"type":"box","size":[140,74,3]}},
            {"name":"Cable channel","shape":{"type":"box","center":[8,0,6],"size":[14,60,8]}}
        ]},"parts":["Back"],"avoidParts":["Cable channel"],"minOpenAreaMm2":1900,
        "minWebMm":2,"slotWidthMm":3
    }]);
    spec
}
