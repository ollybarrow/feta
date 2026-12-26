use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_split_panel",
        "Split one oversized rectangular panel for flat 3D printing. Fit 2–16 editable strips with twin sliding dovetails per seam. Avoid existing holes and check assembled gaps on native and Packed meshes. Use split.sections with print_plates after committing. Read-only proposal.",
        json!({"scene":scene,
            "parts":{"type":"array","items":name,"minItems":1,"maxItems":1,
                "description":"A box with one thin axis or rectangular profile extrusion. Rounded corners and through holes are supported."},
            "bedMm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":1,"maximum":5000},
                "description":"Printer width, depth and height in millimetres."},
            "marginMm":{"type":"number","minimum":0,"maximum":1000,"default":5,
                "description":"Inset on all four bed edges. Use the same margin for print_plates."},
            "keyDepthMm":{"type":"number","minimum":2,"maximum":100,"default":8,
                "description":"Projection of each dovetail. Two tails per seam, each twice this wide at the tip."},
            "clearanceMm":{"type":"number","minimum":0.05,"maximum":2,
                "description":"Minimum assembled gap measured normal to the mating surfaces, in mm."},
            "minWebMm":{"type":"number","minimum":0.1,"maximum":100,"default":3,
                "description":"Stock between the seam and cuts, neighbouring seams and key ends, in mm."}
        }), &["parts","bedMm","clearanceMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Rail","unit":"mm","parts":[
            {"name":"Rail","shape":{"type":"box","size":[300,80,4]}}]},
        "parts":["Rail"],"bedMm":[180,130,60],"marginMm":5,"clearanceMm":0.25
    }]);
    d
}
