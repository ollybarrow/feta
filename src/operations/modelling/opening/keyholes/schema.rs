use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let length = json!({"type":"number","exclusiveMinimum":0});
    let gap = json!({"type":"number","minimum":0.01,"maximum":5});
    let mut d=tool("scene_fit_keyholes",
        "Hang a vertical panel on fixed round-head screws. Infer each keyhole from its screw, check native and Packed entry, travel and seated overlap, return keyholes.motion for simulate_motion. Y up. No load rating. Returns an editable proposal without changing the session.",
        json!({"scene":scene,
        "parts":{"type":"array","minItems":1,"maxItems":1,"items":name,
            "description":"One box or vertical XY or YZ profile extrusion at its seated location."},
        "fromParts":{"type":"array","minItems":1,"maxItems":16,"items":name,"uniqueItems":true,
            "description":"Fixed headed screws, open six-point stepped lathes with 32 or more segments, head-to-tip axis along X or Z."},
        "carry":{"type":"array","items":name,"maxItems":63,"uniqueItems":true,
            "description":"Other exact names moving rigidly with the panel. Check against the screws. Exclude panel and screws."},
        "dropMm":{"type":"number","exclusiveMinimum":0,"description":"Vertical seating stroke. At least the largest head diameter plus twice clearance plus 0.1 mm."},
        "clearanceMm":gap,
        "minOverlapMm":{"type":"number","exclusiveMinimum":0,"description":"Required head coverage of solid panel on each side of the seated neck at the horizontal centreline."},
        "previous":{"type":"object","additionalProperties":false,"required":["dropMm","clearanceMm"],
            "description":"Refit only the previous matching cuts on the same screws. Omit when cutting unmodified stock.",
            "properties":{"dropMm":length,"clearanceMm":gap}}
        }),&["parts","fromParts","dropMm","clearanceMm","minOverlapMm"]);
    let screw = |name: &str, x: i32| {
        json!({"name":name,"shape":{"type":"lathe",
        "origin":[x,12,3.5],"axis":[0,0,-1],"segments":96,
        "profile":[[-3,0],[-3,4.5],[0,4.5],[0,2],[9,2],[9,0]]}})
    };
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"unit":"mm","name":"Wall display","parts":[screw("Left",-40),screw("Right",40),
            {"name":"Back","shape":{"type":"box","center":[0,0,1.5],"size":[120,60,3]}}]},
        "parts":["Back"],"fromParts":["Left","Right"],"dropMm":14,"clearanceMm":0.2,"minOverlapMm":1.5
    }]);
    d
}
