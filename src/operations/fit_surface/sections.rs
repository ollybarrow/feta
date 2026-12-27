//! Convert dimensioned section drawings to a single editable surface.
use super::{tool, Fault};
use crate::operations::{
    surface_error::MAX_POINTS,
    vision::{image_fields, section},
};
use serde_json::{json, Value};

#[cfg(test)]
mod tests;

pub(super) fn descriptor(fit: &Value) -> Value {
    let mut fields = fit["inputSchema"]["properties"].clone();
    let properties = fields.as_object_mut().unwrap();
    properties.remove("grid");
    properties.remove("u");
    let mut drawing = image_fields();
    drawing.as_object_mut().unwrap().remove("crop");
    let xyz = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}});
    drawing["origin"] = xyz.clone();
    drawing["origin"]["description"] =
        json!("World point at the top left outer image corner, including margins.");
    for key in ["right", "down"] {
        drawing[key] = xyz.clone();
        drawing[key]["description"] =
            json!("World displacement per pixel in this image direction, in the input unit.");
    }
    fields["sections"] = json!({"type":"array","minItems":2,"maxItems":64,
        "description":"Ordered registered PNG/JPEG sections with a clear border. One connected run of ink per occupied column, no gaps. At most 4194304 pixels per image, 16777216 total. Up to 16384 traced columns plus checkpoints combined.",
        "items":{"type":"object","properties":drawing,"additionalProperties":false,
        "required":["origin","right","down","imageBase64"]}});
    fields["trace"] = json!({"type":"string","enum":["center","upper","lower"],"default":"center",
        "description":"Use the stroke centre or the upper or lower pixel boundary of a filled section."});
    fields["v"]["description"] =
        json!("Increasing section positions in drawing order. Omit for even spacing.");
    fields["checkpoints"]["description"] =
        json!("Independent XYZ measurements for verification only.");
    let mut d=tool("fit_surface_sections",
        "Loft an editable spline surface from calibrated cross-section drawings. Trace every ink column and align sections by fractional width. Match drawing direction and supply v for uneven spacing. Verify against native and Packed triangles. Use as a model_recipe generator or put the returned part on pass.",
        fields,&["name","sections","tolerance"]);
    // Eleven by seven pixels, a nine-column arch with a clear border.
    let image="iVBORw0KGgoAAAANSUhEUgAAAAsAAAAHCAAAAAD7BeiBAAAAKUlEQVR4nGP8zwAHTAgmAwsDAwMDIwPDfwibkeE/hGD8zwjVgWCh6wUATscIDWDorjQAAAAASUVORK5CYII=";
    let section =
        |y: i32| json!({"origin":[-1.5,y,4.5],"right":[1,0,0],"down":[0,0,-1],"imageBase64":image});
    d["inputSchema"]["examples"] = json!([{"name":"Canopy","unit":"mm","tolerance":0.1,
        "sections":[section(0),section(12)]}]);
    d
}

pub(super) fn run(mut args: Value) -> Result<Value, Fault> {
    let fields = args
        .as_object_mut()
        .ok_or("expected section fitting arguments")?;
    if fields.contains_key("grid") || fields.contains_key("u") {
        return Err("the section drawings determine grid and u".into());
    }
    let Some(Value::Array(drawings)) = fields.remove("sections") else {
        return Err("expected section drawings".into());
    };
    if !(2..=64).contains(&drawings.len()) {
        return Err("supply 2..64 section drawings".into());
    }
    let mode = fields.remove("trace").unwrap_or_else(|| json!("center"));
    let trace = serde_json::from_value(mode.clone())?;
    let mut observations = 0;
    let mut pixels = 0;
    let mut grid = Vec::with_capacity(drawings.len());
    for (i, drawing) in drawings.into_iter().enumerate() {
        let row = section::read(drawing, MAX_POINTS - observations, &mut pixels)
            .map_err(|e| format!("sections[{i}]: {}", e.message))?
            .points(trace);
        observations += row.len();
        grid.push(row);
    }
    let columns: Vec<_> = grid.iter().map(Vec::len).collect();
    fields.insert("grid".into(), serde_json::to_value(grid)?);
    let mut result = super::fit(args, true)?;
    result["report"]["sectionTrace"] = json!({"trace":mode,"columnsPerSection":columns,
        "observations":observations});
    Ok(result)
}
