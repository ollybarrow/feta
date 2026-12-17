use super::{reference, VIEWS};
use crate::operations::vision::{example, tool};
use serde_json::{json, Value};

pub(in crate::operations::vision) fn descriptor() -> Value {
    let pixel = json!({"type":"integer","minimum":0,"maximum":383});
    let args = json!({
        "scene":{"type":"object","description":"Use this Feta scene instead of the active session."},
        "view":{"type":"string","enum":VIEWS,"default":"front"},
        "size":{"type":"integer","minimum":64,"maximum":384,"default":256},
        "target":{"type":"array","items":{"type":"number","minimum":-1e9,"maximum":1e9},"minItems":3,"maxItems":3,"description":"Camera target XYZ in metres. Reuse with frameWidthM to compare edits."},
        "frameWidthM":{"type":"number","minimum":1e-6,"maximum":1e6,"description":"Orthographic field width in metres. Defaults to fitting the scene."},
        "point":{"type":"array","items":pixel,"minItems":2,"maxItems":2,"description":"Pick a visible surface at zero-based [x,y] from the top left. Returns part and worldM or null for background."},
        "region":{"type":"array","items":{"type":"integer","minimum":0,"maximum":384},"minItems":4,"maxItems":4,"description":"Count visible owners in [left,top,width,height] within the image."},
        "requiredParts":{"type":"array","items":{"type":"string","minLength":1},"uniqueItems":true,"maxItems":512,"description":"Fail if any named part misses the visibility thresholds in this view. Other hidden parts are advisory."},
        "minVisibleFraction":{"type":"number","minimum":0,"maximum":1,"default":0.15},
        "minVisiblePixels":{"type":"integer","minimum":1,"maximum":384*384,"default":4},
        "minEdgeContrast":{"type":"integer","minimum":0,"maximum":255,"description":"Optional minimum mean RGB channel difference at shared image boundaries. Requires at least four adjacent sample pairs per pair of parts."},
        "reference":reference::schema(),
        "compact":{"type":"boolean","default":false,"description":"Keep part rows for requirements, selections and findings only. Reports omittedParts. Set images:false separately to omit the PNG."},
        "images":{"type":"boolean","default":true,"description":"Return the shaded diagnostic PNG. Use false for metadata only."},
        "annotate":{"type":"boolean","default":false,"description":"Overlay findings and selections on the PNG. Measurements use the original pixels."}
    });
    example(
        tool("visual_review",
            "Inspect a shaded view for visual defects. Pick pixels and regions to identify parts, locate 3D surface points, explain occlusion and attribute differences from an aligned reference image. Treats geometry as opaque.",
            args,&[]),
        json!({"scene":{"version":1,"name":"Display","parts":[
            {"name":"case","shape":{"type":"box","size":[0.06,0.04,0.01]}},
            {"name":"screen","shape":{"type":"box","center":[0,0,0.006],"size":[0.04,0.02,0.002]}}
        ]},"point":[128,128],"requiredParts":["screen"],"images":false}),
    )
}
