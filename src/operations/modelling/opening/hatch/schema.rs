use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut spec = tool(
        "scene_fit_hatch",
        "Fit a removable service hatch over 1–16 recessed parts. Cut a rounded access opening and matching holes, add a cover with four M3 through bolts and nuts, and verify straight extraction on native and Packed meshes. Returns an editable proposal and a motion plan. Assumes retained nuts and released threads.",
        json!({"scene":scene,
            "parts":{"type":"array","items":name,"minItems":1,"maxItems":1,
                "description":"One profile extrusion or box with a unique thin axis. Leave room for the flange."},
            "fromParts":{"type":"array","items":name,"minItems":1,"maxItems":16,"uniqueItems":true,
                "description":"Components removed together. Include every overhang. They must be behind the same face."},
            "cover":{"type":"string","minLength":1,"maxLength":119,
                "description":"New part name and prefix for the four bolt and nut pairs."},
            "clearanceMm":{"type":"number","minimum":0.1,"maximum":10,
                "description":"Minimum side clearance around the entire projected rectangular envelope."},
            "flangeMm":{"type":"number","minimum":8,"maximum":100,
                "description":"Cover overlap beyond the opening on each edge. Four 3.6 mm holes lie halfway across the overlap."},
            "thicknessMm":{"type":"number","minimum":0.5,"maximum":50},
            "stockLengthsMm":{"type":"array","minItems":1,"maxItems":64,
                "description":"Available M3 lengths from under the head. Require 1 mm beyond the 2.4 mm nut.",
                "items":{"type":"number","exclusiveMinimum":0}}
        }),
        &["parts","fromParts","cover","clearanceMm","flangeMm","thicknessMm","stockLengthsMm"],
    );
    spec["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"unit":"mm","name":"Receiver","parts":[
            {"name":"Back","shape":{"type":"box","size":[140,74,3]}},
            {"name":"Radio","shape":{"type":"box","size":[46,26,3],"center":[0,0,12]}},
            {"name":"Jack","shape":{"type":"box","size":[14,10,4],"center":[23,0,8.5]}}
        ]},
        "parts":["Back"],"fromParts":["Radio","Jack"],"cover":"Lid",
        "clearanceMm":1,"flangeMm":10,"thicknessMm":2,"stockLengthsMm":[8,10,12]
    }]);
    spec
}
