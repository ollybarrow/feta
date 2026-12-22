use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations) fn descriptors() -> Vec<Value> {
    let vector = |description: &str| json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},"description":description});
    let mut d=tool(
        "revolve_profile",
        "Turn a dimensioned shaft, grooved pulley or hollow bushing through 360 degrees. Trim tangent fillets and choose lathe resolution for a surface tolerance in mm. Returns a measured, read-only part in metres for put. Keep material.keep_positions true on Packed export.",
        json!({
            "name":{"type":"string","minLength":1,"maxLength":128},
            "profile_mm":{"type":"array","minItems":3,"maxItems":1024,
                "description":"[axial station, radius] pairs in mm. Either winding. Use all positive radii for a closed annular section, or zero at both ends only for a solid. Do not repeat the first point.",
                "items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}},
            "fillets_mm":{"type":"array","minItems":3,"maxItems":1024,"items":{"type":"number","minimum":0},
                "description":"One tangent radius per profile point. Omit for sharp corners. Use 0 for a sharp corner or an axis endpoint."},
            "tolerance_mm":{"type":"number","exclusiveMinimum":0,"default":0.01,
                "description":"Surface deflection budget including profile chords, ring chords and float rounding. Fails above 256 sides or 1024 profile points."},
            "origin_mm":vector("Station zero in world mm. Defaults to [0,0,0]."),
            "axis":vector("Nonzero direction of increasing station. Defaults to [0,1,0].")
        }),
        &["name","profile_mm"]);
    d["inputSchema"]["examples"] = json!([{
        "name":"pulley","profile_mm":[[0,45],[8,45],[8,32],[22,32],[22,45],[30,45],[30,6],[0,6]],
        "fillets_mm":[2,1,5,5,1,2,0.75,0.75],"tolerance_mm":0.01
    }]);
    vec![d]
}
