use crate::operations::{
    assist::{checks, intent},
    tool,
};
use serde_json::{json, Value};

pub(in crate::operations::assist) fn descriptor() -> Value {
    let range = json!({"type":"number","minimum":-1e6,"maximum":1e6});
    let mut checks = checks::schema();
    checks["maxItems"] = json!(15);
    checks["minItems"] = json!(0);
    checks["description"]=json!("Extra transaction checks. ID visibility is reserved. At most 15 extra checks and intents combined.");
    let mut schema=tool(
        "repair_visual",
        "Diagnose occlusion, then propose a bounded one-axis translation for an explicitly movable part. Recheck every candidate under a fixed camera and all supplied checks. Returns a guarded transaction for a passing live-scene repair. Never edits the scene.",
        json!({
            "scene":{"type":"object","description":"Optional standalone study. Use the active session to receive a replayable transaction."},
            "visual":{"type":"object","description":"visual_review arguments. Supply requiredParts, optional camera, visibility limits, edge contrast or aligned reference. Frames and limits stay fixed.","required":["requiredParts"],
                "properties":{
                    "requiredParts":{"type":"array","items":{"type":"string"},"minItems":1,"maxItems":16,"uniqueItems":true},
                    "minVisibleFraction":{"type":"number","minimum":0,"maximum":1},
                    "minVisiblePixels":{"type":"integer","minimum":1},
                    "view":{"type":"string","enum":["front","side","rear","left","top","bottom","iso"]},
                    "size":{"type":"integer","minimum":64,"maximum":384},
                    "target":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
                    "frameWidthM":{"type":"number","minimum":1e-6,"maximum":1e6},
                    "minEdgeContrast":{"type":"integer","minimum":0,"maximum":255},
                    "reference":{"type":"object"}
                },"additionalProperties":false},
            "move":{"type":"object","description":"Only this part may move. Give inclusive signed offsets in mm from the initial position, on multiples of stepMm. Omit for diagnosis only.",
                "properties":{"part":{"type":"string"},"axis":{"type":"string","enum":["x","y","z"]},
                "minMm":range,"maxMm":range,"stepMm":{"type":"number","minimum":1e-6,"maximum":1e6}},
                "required":["part","axis","minMm","maxMm","stepMm"],"additionalProperties":false},
            "checks":checks,
            "intents":intent::schema(),
            "budget":{"type":"integer","minimum":1,"maximum":32,"default":12,"description":"Maximum translation trials after the baseline."}
        }),&["visual"]);
    schema["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Indicator","unit":"mm","parts":[
            {"name":"lamp","shape":{"type":"box","size":[8,8,1]}},
            {"name":"cover","shape":{"type":"box","center":[0,0,2],"size":[12,16,2]}}
        ]},
        "visual":{"view":"front","size":128,"frameWidthM":0.064,"requiredParts":["lamp"],"minVisibleFraction":1},
        "move":{"part":"cover","axis":"x","minMm":0,"maxMm":11,"stepMm":1}
    }]);
    schema
}
