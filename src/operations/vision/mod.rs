//! Calibrated silhouette measurements and multi-view, part-aware inspections.
//! All image inputs are inline and all proposed changes are returned for review.
mod contours;
pub(super) mod markers;
mod mask;
mod raster;
mod reason;
mod reconstruct;
mod review;
pub(super) mod section;
pub(super) mod template;

pub(super) use review::Inspection;

use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Fault>;

// 16 × 10 black rectangle with a 4 × 4 window, and its 16 × 4 top view.
const FRONT: &str = "iVBORw0KGgoAAAANSUhEUgAAABQAAAAOAQAAAAAHvwFdAAAAJ0lEQVR4nGP8z/CRiYGBgeEAgwETAwMDBH9gQLAZGJgYBOBsRqh6AMPsBem7maFhAAAAAElFTkSuQmCC";
const TOP: &str = "iVBORw0KGgoAAAANSUhEUgAAABQAAAAIAQAAAADR5uJAAAAAHElEQVR4nGP8z/CRiYGBgeEAgwETAwMDDDNCxQFb9ATdeWkhCQAAAABJRU5ErkJggg==";

pub(super) fn image_fields() -> Value {
    json!({
        "imageBase64":{"type":"string","minLength":1,"description":"Inline PNG or JPEG with an isolated object and contrasting background."},
        "mode":{"type":"string","enum":["auto","alpha","dark","light"],"default":"auto"},
        "threshold":{"type":"integer","minimum":0,"maximum":255,"description":"Foreground cutoff. Defaults to 128 for alpha or the midpoint of the brightness range."},
        "crop":{"type":"array","items":{"type":"integer","minimum":0},"minItems":4,"maxItems":4,"description":"Optional [left,top,width,height] crop in pixels to exclude annotation and dimension lines."}
    })
}

fn example(mut item: Value, args: Value) -> Value {
    item["inputSchema"]["examples"] = json!([args]);
    item
}

pub(super) fn descriptors() -> Vec<Value> {
    let width = json!({"type":"number","minimum":0.01,"maximum":1000000,"description":"Measured overall object width in mm, excluding background."});
    let mut front = image_fields();
    front["widthMm"] = width.clone();
    front["interpretation"] = json!({"type":"string","enum":["solid","outline"],"default":"solid","description":"Solid silhouette with cutouts, or separate closed ink outlines on a drawing."});
    front["simplifyPx"] = json!({"type":"number","minimum":0,"maximum":4,"default":0.65,"description":"Maximum contour simplification deviation in pixels. Zero retains pixel steps."});
    let mut pair = front.clone();
    pair["top"] = json!({"type":"object","properties":image_fields(),"required":["imageBase64"],"additionalProperties":false,"description":"Top projection with the same physical width. Image right is +X and down is +Z."});
    front["thicknessMm"] = json!({"type":"number","minimum":0.01,"maximum":1000000});
    let view = json!({"type":"string","enum":raster::VIEWS});
    let mut reference = image_fields();
    reference["view"] = view.clone();
    reference["widthMm"] = width;
    reference["minIoU"] = json!({"type":"number","minimum":0,"maximum":1,"default":0.85});
    vec![
        example(tool("inspect_views",
            "Rasterise an active or supplied scene from multiple angles. Measure framing, per-part occlusion and reference silhouette overlap. Recheck optional corrections without changing the session.",
            json!({
                "scene":{"type":"object","description":"Optional Feta scene in metres."},
                "views":{"type":"array","items":view,"uniqueItems":true,"minItems":1,"maxItems":7,"default":["front","side","top","iso"]},
                "size":{"type":"integer","minimum":64,"maximum":384,"default":128},
                "frameWidthM":{"type":"number","minimum":0.000001,"maximum":1000000,"description":"Fixed camera width for every view in metres. Omit for an automatic fit."},
                "target":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},"description":"Optional world camera target XYZ in metres."},
                "minMarginPx":{"type":"integer","minimum":0,"maximum":32,"default":1},
                "requiredParts":{"type":"array","items":{"type":"string","minLength":1},"uniqueItems":true,"maxItems":512,"description":"Require each listed part to be visible in at least one view."},
                "minVisibleFraction":{"type":"number","minimum":0,"maximum":1,"default":0.15},
                "references":{"type":"array","maxItems":7,"items":{"type":"object","properties":reference,"required":["imageBase64","view"],"additionalProperties":false}},
                "images":{"type":"boolean","default":false,"description":"Include a diagnostic PNG per view, with flat part ID colours."},
                "autoCorrect":{"type":"boolean","default":false,"description":"Try reframing, additional angles and optional resizing using calibrated reference widths. Inspect the proposal before load."}
            }), &[]),
            json!({"scene":{"version":1,"name":"Test","parts":[{"name":"plate","shape":{"type":"box","size":[0.06,0.04,0.01]}}]},"requiredParts":["plate"]})),
        reason::descriptor(),
        example(tool("reverse_image",
            "Turn a calibrated front-view photo, sketch or drawing into an editable mm CAD sketch and a constant-depth extrusion. Traces the largest silhouette and enclosed cutouts.",
            front,&["imageBase64","widthMm","thicknessMm"]),
            json!({"imageBase64":FRONT,"widthMm":32,"thicknessMm":8})),
        example(tool("reverse_orthographic",
            "Intersect calibrated front and top silhouettes to infer an editable CAD visual hull in mm. Both projections must share the same physical width and orientation.",
            pair,&["imageBase64","widthMm","top"]),
            json!({"imageBase64":FRONT,"widthMm":32,"top":{"imageBase64":TOP}})),
    ]
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value> {
    match op {
        "inspect_views" => review::inspect(s, args),
        "visual_review" => reason::run(s, args),
        "reverse_image" | "reverse_orthographic" => reconstruct::build(s, args),
        _ => Err("unknown vision operation".into()),
    }
}
