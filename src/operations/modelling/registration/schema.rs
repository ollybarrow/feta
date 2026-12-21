use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let xyz = json!({"type":"array","minItems":3,"maxItems":3,
        "items":{"type":"number","minimum":-1e9,"maximum":1e9}});
    let mut unit = crate::protocol::schema()["properties"]["unit"].clone();
    unit["default"] = json!("m");
    unit["description"] =
        json!("World unit for landmarks, checkpoints and tolerance. Scene units are independent.");
    let mut descriptor=tool("register_landmarks",
        "Align parts to measured XYZ landmark pairs by a rigid least-squares rotation and translation. No scaling or reflection. Optionally verify independent surface points against native and Packed geometry. Only a passing fit returns a scene for load with ifRevision. Rotation can bake parts to meshes.",
        json!({
            "scene":{"type":"object","required":["version","name","parts"],
                "description":"Editable scene. Omit to use the live session."},
            "parts":{"type":"array","minItems":1,"maxItems":512,"uniqueItems":true,"items":name,
                "description":"Exact part names to move as one rigid group. Defaults to all."},
            "unit":unit,
            "tolerance":{"type":"number","exclusiveMinimum":0,
                "description":"Maximum permitted distance at every pair and checkpoint in the given unit."},
            "pairs":{"type":"array","minItems":3,"maxItems":512,
                "description":"Corresponding world XYZ points before and after alignment. Use at least three non-collinear landmarks.",
                "items":{"type":"object","additionalProperties":false,"required":["source","target"],
                    "properties":{"source":xyz,"target":xyz}}},
            "checkpoints":{"type":"array","maxItems":16,
                "description":"Independent world XYZ samples on target surfaces, up to 4096 points total. One group per selected part. Omit to test only the fitted landmarks.",
                "items":{"type":"object","additionalProperties":false,"required":["name","points"],
                    "properties":{"name":name,"points":{"type":"array","minItems":1,"maxItems":4096,"items":xyz}}}}
        }), &["pairs","tolerance"]);
    descriptor["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Gauge","unit":"mm","parts":[
            {"name":"plate","shape":{"type":"box","size":[60,20,4]}}]},
        "unit":"mm","tolerance":0.01,"pairs":[
            {"source":[-30,-10,2],"target":[60,-10,7]},
            {"source":[30,-10,2],"target":[60,50,7]},
            {"source":[-30,10,2],"target":[40,-10,7]}],
        "checkpoints":[{"name":"plate","points":[[40,50,3],[50,20,3]]}]
    }]);
    vec![descriptor]
}
