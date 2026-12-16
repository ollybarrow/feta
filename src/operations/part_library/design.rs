use super::{json, Fault, Part, Session, Value};

pub(super) fn build(s: &Session, p: &Part, height: Option<f64>) -> Result<Value, Fault> {
    if p.layout.is_none() && height.is_some() {
        return Err("heightMm only applies to KiCad placement records".into());
    }
    let mut params = p.dimensions.clone();
    let mut constraints = json!([]);
    let mut result = json!({"part":p.info(),"units":"mm","up":"Y"});
    let (features, notes) = match p.kind {
        "bearing" => {
            constraints = json!([{"label":"Bore fits the bearing","left":"$bore","op":"<","right":"$outside"}]);
            (json!([
                {"id":"ring","op":"cylinder","axis":"y","origin_mm":[0,0,0],"height_mm":"$width","radius_mm":{"$div":["$outside",2]}},
                {"id":"bore","op":"hole","axis":"y","center_mm":[0,0,0],"target":"ring","diameter_mm":"$bore"}
            ]),"Nominal bearing boundary and through bore only. Raceway, shield, edge radii and tolerances are omitted.")
        }
        "motor" => {
            let half = p.number("mountPitch").unwrap() / 2.;
            result["mountCentersXZMm"] =
                json!([[-half, -half], [half, -half], [half, half], [-half, half]]);
            params.as_object_mut().unwrap().remove("mountPitch");
            constraints =
                json!([{"label":"Shaft fits body","left":"$shaft","op":"<","right":"$side"}]);
            (json!([
                {"id":"body","op":"box","size_mm":["$side","$length","$side"],"center_mm":[0,{"$div":["$length",2]},0]},
                {"id":"shaft","op":"cylinder","axis":"y","origin_mm":[0,{"$div":["$length",2]},0],
                "height_mm":{"$add":["$projection",{"$div":["$length",2]}]},"radius_mm":{"$div":["$shaft",2]}},
                {"id":"motor","op":"union","target":"body","tool":"shaft"}
            ]),"Square motor body with a round shaft along +Y. Mount centres refer to the original face. Boss, holes, flat, leads and corner cuts are omitted.")
        }
        _ => {
            let mut at = [0., 0.];
            let note = if let Some(layout) = &p.layout {
                at = layout.center;
                result["pads"] = json!(layout.pads);
                result["coordinates"]=json!("Rows are [pad label, X, Z] in mm, preserving KiCad XY relative to the footprint origin. Repeated labels are possible.");
                if let Some(h) = height {
                    params["height"] = json!(h);
                }
                "KiCad front courtyard bounding rectangle at the footprint origin. Any extrusion height was provided by the caller. Pads are anchors only. Check real component dimensions and pin assignments against the datasheet."
            } else {
                "User-supplied rectangular body envelope, centred on the mounting plane. Pins and cutouts are omitted."
            };
            let mut features = json!([{"id":"outline","op":"sketch","plane":"xz",
                "profile":{"type":"rectangle","size_mm":["$width","$depth"],"center_mm":at}}]);
            if params.get("height").is_some() {
                features.as_array_mut().unwrap().push(json!({"id":"envelope","op":"extrude","sketch":"outline","distance_mm":"$height"}));
            }
            (features, note)
        }
    };
    let design = json!({"version":1,"name":p.part_number,"units":"mm","parameters":params,
        "constraints":constraints,"features":features});
    let history = crate::cad::tools::run(s, "cad_history", json!({"design":design}))?;
    result["design"] = design;
    result["outputs"] = history["outputs"].clone();
    result["solid"] = json!(p.layout.is_none() || height.is_some());
    result["assumptions"] = json!([
        notes,
        "CAD history checked. Use cad_build to verify an extruded solid."
    ]);
    Ok(result)
}
