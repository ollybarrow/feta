use super::super::tool;
use serde_json::{json, Value};

fn contour() -> Value {
    let point = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}});
    let mut center = point.clone();
    center["default"] = json!([0, 0]);
    let length = json!({"type":"number","exclusiveMinimum":0});
    let circle = json!({
        "type":"object","additionalProperties":false,"required":["type","radius_mm"],
        "properties":{"type":{"const":"circle"},"center_mm":center,"radius_mm":length}
    });
    let rectangle = json!({
        "type":"object","additionalProperties":false,"required":["type","size_mm"],
        "properties":{
            "type":{"const":"rectangle"},"center_mm":center,
            "size_mm":{"type":"array","minItems":2,"maxItems":2,"items":length},
            "radius_mm":{"type":"number","minimum":0,"default":0,
                "description":"Corner radius up to half the shorter side."}
        }
    });
    let slot = json!({
        "type":"object","additionalProperties":false,"required":["type","length_mm","width_mm"],
        "description":"Overall end-to-end length at least as large as width. Positive angle rotates from the first plane axis towards the second.",
        "properties":{
            "type":{"const":"slot"},"center_mm":center,"length_mm":length,
            "width_mm":length,"angle_deg":{"type":"number","default":0}
        }
    });
    let polygon = json!({
        "type":"object","additionalProperties":false,"required":["type","points_mm"],
        "properties":{
            "type":{"const":"polygon"},
            "points_mm":{"type":"array","minItems":3,"maxItems":4096,"items":point}
        }
    });
    json!({"type":"object","oneOf":[circle,rectangle,slot,polygon]})
}

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let plane = json!({"type":"string","enum":["xy","xz","yz"],"default":"xy"});
    let origin = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},"default":[0,0,0]});
    let profile = contour();
    let holes = json!({"type":"array","maxItems":256,"items":profile,
        "description":"Disjoint through holes strictly inside the profile."});
    let sketch = json!({
        "type":"object","additionalProperties":false,"required":["profile"],
        "description":"Pass feature.resolved from a profile_* tool here. Omit all outer profile, holes, plane and origin_mm fields.",
        "properties":{
            "id":name,"op":{"const":"sketch"},"suppressed":{"const":false},
            "plane":plane,"origin_mm":origin,"profile":profile,"holes":holes
        }
    });
    let mut row = tool(
        "extrude_profile",
        "Extrude a profile with optional holes or a resolved sketch into a native editable solid. Supports rounded mounting plates, circles, slots and polygons in mm. Returns mesh measurements and a metre part for put with ifRevision. Up to 4096 sampled points per contour and 8192 total.",
        json!({
            "name":name,
            "distance_mm":{"type":"number","not":{"const":0},"description":"Signed extrusion along the plane normal."},
            "tolerance_mm":{"type":"number","exclusiveMinimum":0,"default":0.01,
                "description":"Maximum deviation for sampled arcs and mesh coordinate rounding."},
            "plane":plane,"origin_mm":origin,"profile":profile,"holes":holes,"sketch":sketch
        }),
        &["name", "distance_mm"],
    );
    let schema = &mut row["inputSchema"];
    schema["if"] = json!({"required":["sketch"]});
    schema["then"] =
        json!({"properties":{"profile":false,"holes":false,"plane":false,"origin_mm":false}});
    schema["else"] = json!({"required":["profile"]});
    schema["examples"] = json!([{
        "name":"mount","distance_mm":5,
        "profile":{"type":"rectangle","size_mm":[100,60],"radius_mm":8},
        "holes":[{"type":"circle","center_mm":[-32,0],"radius_mm":4},
                 {"type":"slot","center_mm":[20,0],"length_mm":30,"width_mm":8,"angle_deg":30}]
    }]);
    vec![row]
}
