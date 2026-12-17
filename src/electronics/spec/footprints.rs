use super::Pad;
use serde_json::{json, Value};

// Library entries use centred local coordinates. The saved plan also supports
// custom or imported pad layouts, without resolving external footprint files.
fn footprint(kind: &str) -> Result<([f64; 3], Vec<Pad>), String> {
    let mut pads = Vec::new();
    let mut add = |x, y, w, h, shape: &str, drill| {
        pads.push(Pad {
            pin: (pads.len() + 1).to_string(),
            at_mm: [x, y],
            size_mm: [w, h],
            shape: shape.into(),
            drill_mm: drill,
            net: String::new(),
        });
    };
    let body = match kind {
        "R_0805" | "C_0805" | "LED_0805" => {
            for x in [-1., 1.] {
                add(x, 0., 1.1, 1.4, "rect", 0.);
            }
            [2., 1.25, 0.8]
        }
        "SOIC_8" | "DIP_8" => {
            let dip = kind == "DIP_8";
            let (x, pitch) = if dip { (3.81, 2.54) } else { (2.7, 1.27) };
            for sign in [-1., 1.] {
                for i in 0..4 {
                    let y = sign * (1.5 - i as f64) * pitch;
                    if dip {
                        add(x * sign, y, 1.6, 1.6, "circle", 0.85);
                    } else {
                        add(x * sign, y, 1.5, 0.65, "rect", 0.);
                    }
                }
            }
            if dip {
                [6.5, 9.8, 3.5]
            } else {
                [3.9, 4.9, 1.6]
            }
        }
        "TestPoint" => {
            add(0., 0., 1.8, 1.8, "circle", 0.);
            [1.8, 1.8, 0.04]
        }
        "Terminal_2" => {
            for x in [-2.54, 2.54] {
                add(x, 0., 2.6, 2.6, "circle", 1.3);
            }
            [10.16, 7., 8.]
        }
        _ => {
            let count=kind.strip_prefix("Header_1x").and_then(|s|s.parse::<usize>().ok())
                .filter(|n|(1..=32).contains(n))
                .ok_or_else(||format!("unknown footprint {kind:?}. Supply custom pads and body_mm or run feta electronics catalog"))?;
            for i in 0..count {
                add(
                    (i as f64 - (count - 1) as f64 / 2.) * 2.54,
                    0.,
                    1.75,
                    1.75,
                    if i == 0 { "rect" } else { "circle" },
                    1.,
                );
            }
            [count as f64 * 2.54, 2.54, 2.5]
        }
    };
    Ok((body, pads))
}

pub fn catalog() -> Value {
    let mut names = vec![
        "R_0805",
        "C_0805",
        "LED_0805",
        "SOIC_8",
        "DIP_8",
        "TestPoint",
        "Terminal_2",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    names.extend((1..=32).map(|n| format!("Header_1x{n}")));
    let entries: Vec<_> = names
        .iter()
        .map(|n| {
            let (body, pads) = footprint(n).unwrap();
            json!({"footprint":n,"body_mm":body,"pads":pads})
        })
        .collect();
    json!({"footprints":entries,"guide":"docs/electronics.md","units":"mm","origin":"top left"})
}

pub(super) fn expand(v: &mut Value) -> Result<(), String> {
    if let Some(items) = v.get_mut("components").and_then(Value::as_array_mut) {
        if items.len() > 128 {
            return Err("board exceeds 128 components".into());
        }
        for c in items {
            let Some(fields) = c.as_object_mut() else {
                return Err("expected a component object".into());
            };
            if !fields.contains_key("pads") {
                let id = fields
                    .get("footprint")
                    .and_then(Value::as_str)
                    .ok_or("expected footprint")?;
                let (body, mut pads) = footprint(id)?;
                if let Some(nets) = fields.remove("nets") {
                    let nets: Vec<String> = serde_json::from_value(nets)
                        .map_err(|_| "nets must be a list of strings")?;
                    if nets.len() != pads.len() {
                        return Err(
                            "supply one net per footprint pad (empty string for an unused pin)"
                                .into(),
                        );
                    }
                    for (pad, net) in pads.iter_mut().zip(nets) {
                        pad.net = net;
                    }
                }
                fields.insert("pads".into(), json!(pads));
                fields.entry("body_mm").or_insert(json!(body));
            }
        }
    }
    Ok(())
}
