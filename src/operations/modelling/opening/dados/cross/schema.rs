use super::super::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let boards = |about: &str| json!({"description":about,"type":"array","items":name,"uniqueItems":true,"minItems":1,"maxItems":12});
    let mut d = tool("scene_fit_cross_laps",
        "Fit interlocking shelves and dividers. Cut opposed half-depth slots in two perpendicular families of box panels, up to 36 full crossings. Return editable profiles and native and Packed clearance checks. Use move on the resulting grid to shift one panel and refit all mating slots. Does not change the session.",
        json!({"scene":scene,
            "parts":boards("Parallel boards cut from the positive end of the shared depth axis."),
            "fromParts":boards("Crossing boards cut from the negative end. These also change."),
            "clearanceMm":{"type":"number","minimum":0.01,"maximum":10,
                "description":"Minimum gap at each side of a slot and between opposing slot floors."},
            "minWebMm":{"type":"number","exclusiveMinimum":0,"default":1,
                "description":"Minimum remaining stock beside and behind each slot and engagement in the overlap."},
            "move":{"type":"object","additionalProperties":false,"required":["part","byMm"],
                "description":"Only on an unchanged fitted grid with the same groups and clearance. Rebuild matching slots at the new position.",
                "properties":{"part":name,"byMm":{"type":"number",
                    "description":"Signed shift along the selected board's inferred thickness axis, in mm."}}}
        }), &["parts","fromParts","clearanceMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Cubby","unit":"mm","parts":[
            {"name":"Shelf","shape":{"type":"box","size":[400,18,200]}},
            {"name":"Divider","shape":{"type":"box","size":[12,300,180]}}
        ]},"parts":["Shelf"],"fromParts":["Divider"],"clearanceMm":0.2,"minWebMm":8
    }]);
    d
}
