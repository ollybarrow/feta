use crate::operations::tool;
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let count = json!({"type":"integer","minimum":18,"maximum":64});
    let length = json!({"type":"number","exclusiveMinimum":0});
    let mut d = tool("scene_fit_geared_rocker",
        "Drive a rocker from a spur pair on three fixed parallel pins. Fit the crank bore directly in the follower for a requested swing once per whole number of input turns. Return six editable solids, verified bore and tooth gaps and gearedRocker.motion for simulate_motion. Read-only kinematics, no load simulation.",
        json!({"scene":scene,
            "parts":{"type":"array","items":name,"minItems":3,"maxItems":3,"uniqueItems":true,
                "description":"Fixed driver pin, crank gear pin, rocker pin. Solid circle profile extrusions."},
            "names":{"type":"array","items":name,"minItems":6,"maxItems":6,"uniqueItems":true,
                "description":"Driver gear, crank gear, rocker, rod, crank stud, rocker stud."},
            "driverTeeth":count,
            "drivenTeeth":{"description":"Whole multiple of driverTeeth for an exact loop.","type":"integer","minimum":18,"maximum":64},
            "swingDeg":{"description":"Rocker travel in degrees. Leave 1 mm between the eccentric bore and the shaft bore or tooth roots.","type":"number","minimum":5,"maximum":150},
            "rockerMm":length,"couplerMm":length,
            "widthMm":{"description":"Width across the arm and rod.","type":"number","exclusiveMinimum":0},
            "thicknessMm":{"description":"Shared face width of wheels and links.","type":"number","exclusiveMinimum":0},
            "studRadiusMm":length,
            "boreClearanceMm":{"type":"number","minimum":0.01,"maximum":5,"description":"Minimum radial gap at rest."},
            "axialGapMm":{"type":"number","minimum":0.1,"description":"Clearance above the highest pin to the rod."},
            "backlashMm":{"type":"number","minimum":0.05,"maximum":2,"description":"Total circular backlash at pitch, at most half the module."},
            "replace":{"type":"boolean","default":false,"description":"Refit all six names and preserve finishes. Omit for new parts."}}),
        &["parts","names","driverTeeth","drivenTeeth","swingDeg","rockerMm","couplerMm","widthMm","thicknessMm","studRadiusMm","boreClearanceMm","axialGapMm","backlashMm"]);
    let pin = |name: &str, x: i32| {
        json!({"name":name,"shape":{"type":"profile_extrusion","origin":[x,0,-6],
        "distance":12,"tolerance":0.005,"profile":{"type":"circle","radius":3}}})
    };
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"unit":"mm","name":"Flapping toy","parts":[pin("Input pin",0),pin("Middle pin",45),pin("Output pin",125)]},
        "parts":["Input pin","Middle pin","Output pin"],
        "names":["Driver","Follower","Rocker","Rod","Crank stud","Rocker stud"],
        "driverTeeth":20,"drivenTeeth":40,"swingDeg":45,"rockerMm":40,"couplerMm":80,
        "widthMm":10,"thicknessMm":4,"studRadiusMm":2,"boreClearanceMm":0.2,"axialGapMm":0.5,"backlashMm":0.2
    }]);
    d
}
