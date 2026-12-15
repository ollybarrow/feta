use super::{check_graphic, layer, minus, net_name, property, Nets, Node, Result, Value, XY};
use serde_json::json;

fn world(at: XY, angle: f64, p: XY) -> XY {
    let (s, c) = angle.to_radians().sin_cos();
    [at[0] + p[0] * c + p[1] * s, at[1] - p[0] * s + p[1] * c]
}

fn validate_footprint(f: &Node) -> Result<()> {
    if layer(f)? != "F.Cu" {
        return Err("only front-side KiCad footprints are supported".into());
    }
    for n in f.list().iter().skip(2) {
        match n.tag() {
            "zone" | "net_tie_pad_groups" | "embedded_files" => {
                return Err(format!("unsupported KiCad footprint item {}", n.tag()))
            }
            "property" => check_graphic(n)?,
            key if key.starts_with("fp_") => check_graphic(n)?,
            _ => {}
        }
    }
    Ok(())
}

fn drill(pad: &Node) -> Result<f64> {
    let Some(d) = pad.find("drill")? else {
        return Ok(0.);
    };
    if d.list().len() != 2 || d.get(1)? == "oval" {
        return Err("unsupported KiCad slotted or offset drill".into());
    }
    d.number(1)
}

pub(super) fn read(
    f: &Node,
    origin: XY,
    nets: &Nets,
    holes: &mut Vec<Value>,
) -> Result<Option<Value>> {
    validate_footprint(f)?;
    let anchor = f.need("at")?;
    let angle = anchor.angle()?;
    let mut at = minus(anchor.xy()?, origin);
    let mut pads = Vec::new();
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut mechanical = false;
    for p in f.many("pad") {
        let kind = p.get(2)?;
        let shape = p.get(3)?;
        let location = p.need("at")?;
        let pos = location.xy()?;
        let mut size = p.need("size")?.xy()?;
        let drill = drill(p)?;
        let net = p
            .find("net")?
            .map(|n| net_name(n, nets))
            .transpose()?
            .unwrap_or("");
        if p.find("padstack")?.is_some()
            || p.find("primitives")?.is_some()
            || p.find("remove_unused_layers")?
                .map(|n| n.get(1))
                .transpose()?
                .is_some_and(|v| v != "no")
        {
            return Err("unsupported KiCad pad stack or conditional copper".into());
        }
        if kind == "np_thru_hole" {
            if shape != "circle" || !net.is_empty() || drill <= 0. || size != [drill; 2] {
                return Err(
                    "expected an unconnected round NPTH hole without an annular ring".into(),
                );
            }
            holes.push(json!({"at_mm":world(at,angle,pos),"diameter_mm":drill}));
            mechanical = true;
            continue;
        }
        let layers = p.need("layers")?;
        let on = |layer: &str| {
            layers
                .list()
                .iter()
                .skip(1)
                .any(|n| n.atom().ok() == Some(layer))
        };
        match kind {
            "smd" if drill == 0. && on("F.Cu") && !on("B.Cu") && !on("*.Cu") => {}
            "thru_hole" if drill > 0. && (on("*.Cu") || on("F.Cu") && on("B.Cu")) => {}
            _ => {
                return Err(format!(
                    "unsupported KiCad pad type, drill or layers on pin {}",
                    p.get(1)?
                ))
            }
        }
        if !matches!(shape, "rect" | "oval" | "circle") {
            return Err(format!("unsupported KiCad pad shape {shape}"));
        }
        // KiCad pad angles are absolute. Feta pads share the footprint's
        // axes, with an equivalent size swap for quarter turns.
        if shape != "circle" {
            let relative = (location.angle()? - angle).rem_euclid(180.);
            if (relative - 90.).abs() < 1e-7 {
                size.swap(0, 1)
            } else if relative.min(180. - relative) > 1e-7 {
                return Err("KiCad pad rotates independently of footprint".into());
            }
        }
        for k in 0..2 {
            lo[k] = lo[k].min(pos[k] - size[k] / 2.);
            hi[k] = hi[k].max(pos[k] + size[k] / 2.);
        }
        pads.push(json!({"pin":p.get(1)?,"shape":shape,"at_mm":pos,"size_mm":size,"drill_mm":drill,"net":net}));
    }
    if mechanical && pads.is_empty() {
        return Ok(None);
    }
    let reference = property(f, "Reference")?.ok_or("missing KiCad footprint reference")?;
    let value = property(f, "Value")?.unwrap_or(reference);
    let color = property(f, "FetaColor")?.unwrap_or("#303845");
    let body = if let Some(text) = property(f, "FetaBodyMM")? {
        let numbers = text
            .split_whitespace()
            .map(str::parse::<f64>)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| "invalid KiCad body dimensions")?;
        if numbers.len() != 3 || numbers.iter().any(|x| !x.is_finite() || *x <= 0.) {
            return Err("invalid KiCad body dimensions".into());
        }
        [numbers[0], numbers[1], numbers[2]]
    } else {
        if pads.is_empty() {
            return Err(format!(
                "cannot infer envelope for KiCad footprint {reference:?} without pads"
            ));
        }
        // Most external footprints have no body dimensions. Centre a generic
        // envelope on the pad field without moving any pad in board space.
        let offset = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
        at = world(at, angle, offset);
        for p in &mut pads {
            let xy: XY = serde_json::from_value(p["at_mm"].take()).map_err(|e| e.to_string())?;
            p["at_mm"] = json!(minus(xy, offset));
        }
        [hi[0] - lo[0], hi[1] - lo[1], 2.]
    };
    Ok(Some(
        json!({"reference":reference,"value":value,"footprint":f.get(1)?,"at_mm":at,
        "rotation_deg":angle,"body_mm":body,"color":color,"pads":pads}),
    ))
}
