//! Revision-bound cutting outlines without mutating the assembly.
mod layout;
mod panel;
mod paths;

use super::{arg, optional, tool, Fault, Mesh, Session};
use crate::{glb, inspect::import, operations::delivery};
use panel::Panel;
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hasher};

type Point = [f64; 2];

#[derive(Clone, Copy)]
struct Stock {
    size: Point,
    margin: f64,
    gap: f64,
    rotate: bool,
}

pub(super) fn descriptor(name: &Value) -> Value {
    tool("panel_cut_sheet",
        "Nest named panels of one thickness on a single sheet. Return a 1:1 mm DXF of closed nominal cutting outlines and openings checked against native and Packed edges. Select boxes with a unique thin axis or profile extrusions. Maximum chord error 0.05 mm. Apply kerf compensation in CAM.",
        json!({
            "parts":{"type":"array","items":name,"uniqueItems":true,"minItems":1,"maxItems":64},
            "sheetMm":{"type":"array","items":{"type":"number","exclusiveMinimum":0,"maximum":1000000},
                "minItems":2,"maxItems":2,"description":"Stock width and height in mm."},
            "gapMm":{"type":"number","minimum":0,"maximum":1000000,"default":3,
                "description":"Minimum gap between finished panel bounds."},
            "marginMm":{"type":"number","minimum":0,"maximum":1000000,"default":5},
            "allowRotate":{"type":"boolean","default":false,
                "description":"Allow a 90 degree rotation in the profile plane if grain permits."}
        }),
        &["parts","sheetMm"])
}

impl Stock {
    fn read(args: &Value) -> Result<Self, Fault> {
        let size: Point = arg(args, "sheetMm")?;
        let margin = optional(args, "marginMm", 5.)?;
        let gap = optional(args, "gapMm", 3.)?;
        let rotate = optional(args, "allowRotate", false)?;
        if ![gap, margin].into_iter().all(|x| (0.0..=1e6).contains(&x))
            || size.iter().any(|&x| x <= 2. * margin || x > 1e6)
        {
            return Err("use a positive sheet with room for both margins, nonnegative gap and all dimensions at most 1000000 mm".into());
        }
        Ok(Self {
            size,
            margin,
            gap,
            rotate,
        })
    }
}

pub(super) fn render(s: &Session, meshes: &[&Mesh], args: &Value) -> Result<Value, Fault> {
    let stock = Stock::read(args)?;
    if !(1..=64).contains(&meshes.len()) {
        return Err("select 1 to 64 panels".into());
    }
    let mut panels = Vec::new();
    let mut count = 0;
    for mesh in meshes {
        let part = s.part(&mesh.name).ok_or("missing source panel")?;
        let panel = Panel::read(&part.shape)?;
        count += panel.rings.iter().map(Vec::len).sum::<usize>();
        if count > 65536 {
            return Err("cut sheet exceeds 65536 contour vertices".into());
        }
        panels.push(panel);
    }
    let thickness = panels[0].thickness();
    if panels
        .iter()
        .any(|p| (p.thickness() - thickness).abs() > 1e-6)
    {
        return Err("select panels of a single thickness per sheet".into());
    }
    let layout = layout::layout(&panels, stock)?;
    let mut placements = Vec::new();
    let mut peak: f64 = 0.;
    let mut area = 0.;
    for ((p, m), slot) in panels.iter().zip(meshes).zip(&layout) {
        let packed = import::glb(&glb::packed(&[m])?)?;
        let copy = packed.meshes.first().ok_or("missing Packed panel")?;
        let error = p.check(m)?.max(p.check(copy)?);
        peak = peak.max(error);
        area += p.area();
        placements.push(json!({
            "part":m.name,"plane":p.plane,"sourceMinMm":p.min.map(|x| x*1000.),
            "originMm":slot.origin,"sizeMm":slot.size,"rotationDeg":if slot.rotated {90} else {0},
            "holes":p.rings.len()-1,"maxErrorMm":error,"maxChordErrorMm":p.chord_mm,
        }));
    }
    let (file, contours) = paths::write(&panels, &layout)?;
    // Several stock selections can be exported from a single revision.
    let mut hash = DefaultHasher::new();
    hash.write(&file);
    hash.write(&serde_json::to_vec(args)?);
    let name = format!("panels-r{}-{:016x}.dxf", s.revision, hash.finish());
    let mut out = delivery::resource(&name, "image/vnd.dxf", &file);
    let info = json!({
        "sheetMm":stock.size,"gapMm":stock.gap,"marginMm":stock.margin,
        "thicknessMm":thickness,"placements":placements,"maxErrorMm":peak,
        "maxChordErrorMm":panels.iter().map(|p| p.chord_mm).fold(0.,f64::max),
        "contourCount":contours,"vertexCount":count,"kerfCompensated":false,
        "utilization":area/(stock.size[0]*stock.size[1])
    });
    if let (Some(fields), Value::Object(report)) = (out.as_object_mut(), info) {
        fields.extend(report);
    }
    Ok(out)
}
