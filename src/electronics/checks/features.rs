//! Expand board components and artwork into per-layer test geometry.
use super::{number, pair, Feature, Findings, Frame, Kind, Shape, EPS};
use serde_json::Value;

const FRONT: u8 = 1;
const BACK: u8 = 2;
const BOTH: u8 = FRONT | BACK;
const MAX_FEATURES: usize = 8192;

fn list(v: &Value) -> Result<&[Value], String> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "expected a PCB array".to_owned())
}
fn text(v: &Value) -> Result<&str, String> {
    v.as_str().ok_or_else(|| "expected a PCB label".to_owned())
}

pub(super) fn features<'a>(
    plan: &'a Value,
    findings: &mut Findings,
) -> Result<Vec<Feature<'a>>, String> {
    let mut items = vec![];
    let mut add = |item| -> Result<(), String> {
        if items.len() >= MAX_FEATURES {
            return Err(
                "PCB checks support at most 8192 bodies, pads, drill holes and segments combined"
                    .into(),
            );
        }
        items.push(item);
        Ok(())
    };
    for c in list(&plan["components"])? {
        let reference = text(&c["reference"])?;
        let frame = Frame::new(pair(&c["at_mm"])?, number(&c["rotation_deg"])?);
        let size = pair(&c["body_mm"])?;
        if size[0] > 0. && size[1] > 0. {
            add(Feature::new(
                reference.into(),
                Kind::Body,
                "",
                FRONT,
                frame.land(size, false),
            ))?;
        }
        for p in list(&c["pads"])? {
            let label = format!("{reference}.{}", text(&p["pin"])?);
            let net = text(&p["net"])?;
            let pad = frame.offset(pair(&p["at_mm"])?);
            let drill = number(&p["drill_mm"])?;
            let size = pair(&p["size_mm"])?;
            if drill > 0. {
                if drill + EPS >= size[0].min(size[1]) {
                    findings.warn(|| format!("{label} has no annular copper around its drill."));
                }
                add(Feature::new(
                    format!("drill at {label}"),
                    Kind::Drill,
                    "",
                    BOTH,
                    pad.land([drill; 2], true),
                ))?;
            }
            let layers = if drill > 0. { BOTH } else { FRONT };
            add(Feature::new(
                label,
                Kind::Pad,
                net,
                layers,
                pad.land(size, p["shape"] != "rect"),
            ))?;
        }
    }
    for (index, track) in list(&plan["traces"])?.iter().enumerate() {
        let layer = if track["layer"] == "B.Cu" {
            BACK
        } else {
            FRONT
        };
        let net = text(&track["net"])?;
        let width = number(&track["width_mm"])?;
        for (segment, points) in list(&track["points_mm"])?.windows(2).enumerate() {
            let shape = Shape::trace(pair(&points[0])?, pair(&points[1])?, width)?;
            let id = format!("trace {} segment {}", index + 1, segment + 1);
            add(Feature::new(id, Kind::Track, net, layer, shape))?;
        }
    }
    for (index, hole) in list(&plan["holes"])?.iter().enumerate() {
        let frame = Frame::new(pair(&hole["at_mm"])?, 0.);
        let circle = frame.land([number(&hole["diameter_mm"])?; 2], true);
        add(Feature::new(
            format!("hole {}", index + 1),
            Kind::Hole,
            "",
            BOTH,
            circle,
        ))?;
    }
    Ok(items)
}
