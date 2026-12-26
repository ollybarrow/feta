use crate::operations::{tool, vision};
use serde_json::{json, Value};

pub(in crate::operations::modelling) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut fields = vision::image_fields();
    fields["scene"] = scene.clone();
    fields["parts"] = json!({"type":"array","items":name,"minItems":1,"maxItems":1,
        "description":"One rectangular profile extrusion or box with one thin dimension. Its dimensions calibrate the image."});
    fields["toleranceMm"] = json!({"type":"number","minimum":0.01,"maximum":2,
        "description":"Maximum measured wall error in mm. Keep matching native openings within this tolerance."});
    fields["maxChangeMm"] = json!({"type":"number","minimum":0,"maximum":100,"default":0,
        "description":"Zero adds missing cuts. A positive value only revises existing same-kind openings, bounding corresponding rim displacement in mm. Reject ambiguous matches."});
    let mut d=tool("scene_fit_template",
        "Fit editable circular bores and rectangular windows from an angled image to one panel. Use one upright, solid, square-cornered stencil with a clear border at panel scale. Image right and up map to positive sketch axes. Correct perspective, check native and Packed walls. Read-only proposal.",fields,&["parts","imageBase64","toleranceMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Dial","unit":"mm","parts":[
            {"name":"Cover","shape":{"type":"box","size":[48,32,2]}}]},
        "parts":["Cover"],"imageBase64":"iVBORw0KGgoAAAANSUhEUgAAAIAAAABgAQAAAAD9AUfkAAAAOklEQVR4nGP8z4AKmBhGtAALAwMjEvf/oHHYsBZggVD/GWChP1gcNoQFoGHKiFvFqAD1BRhHy1MUAAD+1wTEey0I3QAAAABJRU5ErkJggg==","toleranceMm":0.4
    }]);
    d
}
