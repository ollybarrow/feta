use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let radius = json!({"type":"number","exclusiveMinimum":0,"maximum":1e9,
        "description":"Centerline radius in mm, greater than half the outside diameter."});
    let mut d=tool(
        "sweep_tube",
        "Bend a hollow tube or pipe along a 3D route. Get a measured mesh_buffer part in metres and a bend schedule with straight lengths, roll and arc lengths. Read-only. Use put and retain material.keep_positions on Packed export.",
        json!({
            "name":{"type":"string","minLength":1,"maxLength":128},
            "path_mm":{"type":"array","minItems":2,"maxItems":128,
                "items":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":-1e9,"maximum":1e9}},
                "description":"Start, tangent intersections and end in world XYZ mm. Each interior point must turn. Omit both bend fields for a two-point straight."},
            "outside_mm":{"type":"number","exclusiveMinimum":0,"maximum":1e9,"description":"Outside diameter in mm."},
            "wall_mm":{"type":"number","exclusiveMinimum":0,"description":"Wall thickness in mm, less than half the diameter."},
            "bend_radius_mm":radius,
            "bend_radii_mm":{"type":"array","minItems":1,"maxItems":126,"items":radius,
                "description":"One radius per interior point, in order. Use this or a single bend_radius_mm."},
            "tolerance_mm":{"type":"number","exclusiveMinimum":0,"maximum":1e9,"default":0.05,
                "description":"Surface deflection including float rounding. Limits of 512 sides, 1024 rings and 100000 vertices."}
        }),
        &["name","path_mm","outside_mm","wall_mm"]);
    d["inputSchema"]["examples"] = json!([{
        "name":"tube","outside_mm":18,"wall_mm":2,"tolerance_mm":0.05,
        "path_mm":[[0,0,0],[0,0,80],[105,0,80],[105,90,80]],"bend_radii_mm":[24,32]
    }]);
    vec![d]
}
