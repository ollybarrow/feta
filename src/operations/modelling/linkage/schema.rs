use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let positive = json!({"type":"number","exclusiveMinimum":0});
    let mut d=tool("scene_fit_linkage",
        "Fit a rigid four-bar crank rocker to two fixed pins for a requested output swing per full turn. Create three bored links and two moving studs, verify native and Packed bore gaps at rest and return linkage.motion for simulate_motion. Positive elbow only. No other obstacle or load checks. Read-only.",
        json!({"scene":scene,
        "parts":{"type":"array","items":name,"minItems":2,"maxItems":2,"uniqueItems":true,
            "description":"Fixed input and output pins in order, solid circle profile extrusions on parallel axes."},
        "names":{"type":"array","items":name,"minItems":5,"maxItems":5,"uniqueItems":true,
            "description":"Crank, rocker, connecting rod, crank stud and rocker stud, in order."},
        "swingDeg":{"type":"number","minimum":5,"maximum":150,"description":"Total rocker travel in degrees. Feta solves the crank length."},
        "rockerMm":{"description":"Output arm pivot spacing in mm.","type":"number","exclusiveMinimum":0},
        "couplerMm":{"description":"Rod pivot spacing in mm.","type":"number","exclusiveMinimum":0},
        "widthMm":positive,"thicknessMm":positive,"studRadiusMm":positive,
        "boreClearanceMm":{"type":"number","minimum":0.01,"maximum":5,"description":"Minimum radial clearance at rest, up to 0.05 mm extra."},
        "axialGapMm":{"type":"number","minimum":0.1,"description":"Gap from the higher pin end to the underside of the connecting rod."},
        "replace":{"type":"boolean","default":false,"description":"Refit all five existing names and keep their finishes. Omit to create new parts."}}),
        &["parts","names","swingDeg","rockerMm","couplerMm","widthMm","thicknessMm","studRadiusMm","boreClearanceMm","axialGapMm"]);
    let pin = |name: &str, x: i32| {
        json!({"name":name,"shape":{"type":"profile_extrusion",
        "origin":[x,0,-6],"distance":12,"tolerance":0.005,"profile":{"type":"circle","radius":3}}})
    };
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"unit":"mm","name":"Flapping toy","parts":[pin("Wheel pin",0),pin("Wing pin",60)]},
        "parts":["Wheel pin","Wing pin"],"names":["Crank","Rocker","Rod","Crank stud","Rocker stud"],
        "swingDeg":45,"rockerMm":30,"couplerMm":60,"widthMm":10,"thicknessMm":3,
        "studRadiusMm":2,"boreClearanceMm":0.2,"axialGapMm":0.5
    }]);
    d
}
