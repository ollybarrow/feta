//! Read-only, revision-bound paper output for an authored panel.
use super::{arg, optional, tool, Fault, Session};
use crate::{
    drawing,
    model::Shape,
    operations::{delivery, modelling},
};
use serde_json::{json, Value};

pub(super) fn descriptor(name: &Value) -> Value {
    tool("drill_template",
        "Return a full-size (1:1) PDF drill template for a profile extrusion with 1-32 circular through holes. Verifies native and Packed bores within 0.05 mm, tiles up to 16 sheets. Print at actual size and check both 50 mm scales.",
        json!({"part":name,"paper":{"type":"string","enum":["A4","Letter"],"default":"A4"},
            "reverse":{"type":"boolean","default":false,
                "description":"Mirror horizontally for use from the negative axis side. Default is the front (+Z), side (+X) or top (+Y) view."}}),
        &["part"])
}

pub(super) fn render(s: &Session, args: &Value) -> Result<Value, Fault> {
    let name: String = arg(args, "part")?;
    let paper: String = optional(args, "paper", "A4".to_owned())?;
    let reverse: bool = optional(args, "reverse", false)?;
    let part = s
        .part(&name)
        .ok_or_else(|| format!("unknown part {name:?}"))?;
    let Shape::ProfileExtrusion(spec) = &part.shape else {
        return Err("a drill template requires a profile extrusion".into());
    };
    let (index, mesh) = s
        .meshes()
        .into_iter()
        .enumerate()
        .find(|(_, m)| m.name == name)
        .ok_or("missing mesh for selected panel")?;
    let mut report = modelling::check_panel(mesh, spec)?;
    let template = drawing::drill::render(&name, spec, &paper, reverse, s.revision)?;
    if template.bytes.len() > 6 << 20 {
        return Err("template exceeds 6 MiB".into());
    }
    // A finished sketch has no provenance for the original transfer clearance.
    let out = report.as_object_mut().ok_or("missing panel report")?;
    out.remove("radialClearanceMm");
    let holes = out["holes"]
        .as_array_mut()
        .ok_or("missing verified holes")?;
    if holes.len() != template.marks.len() {
        return Err("drill mark count differs from checked holes".into());
    }
    for (hole, mark) in holes.iter_mut().zip(template.marks) {
        let hole = hole.as_object_mut().ok_or("missing verified bore")?;
        hole.remove("sourceDiameterMm");
        hole.remove("source");
        hole.insert("sheetMm".into(), json!(mark));
    }
    let side = if reverse { "mirrored" } else { "normal" };
    let filename = format!("drill-{}-r{}-{paper}-{side}.pdf", index + 1, s.revision);
    let resource = delivery::resource(&filename, "application/pdf", &template.bytes);
    for value in [template.info, resource] {
        let Value::Object(fields) = value else {
            return Err("invalid template metadata".into());
        };
        out.extend(fields);
    }
    Ok(report)
}
