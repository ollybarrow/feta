use crate::model;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) type P = [f64; 2];
fn thickness() -> f64 {
    1.6
}
fn clearance() -> f64 {
    0.2
}
fn edge() -> f64 {
    0.25
}
fn color() -> String {
    "#283447".into()
}
fn front() -> String {
    "F.Cu".into()
}
fn rect() -> String {
    "rect".into()
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Board {
    pub version: u32,
    pub name: String,
    pub size_mm: P,
    #[serde(default = "thickness")]
    pub thickness_mm: f64,
    #[serde(default = "clearance")]
    pub clearance_mm: f64,
    #[serde(default = "edge")]
    pub edge_clearance_mm: f64,
    pub components: Vec<Component>,
    #[serde(default)]
    pub traces: Vec<Trace>,
    #[serde(default)]
    pub holes: Vec<Hole>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hole {
    pub at_mm: P,
    pub diameter_mm: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Component {
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub at_mm: P,
    #[serde(default)]
    pub rotation_deg: f64,
    pub body_mm: [f64; 3],
    #[serde(default = "color")]
    pub color: String,
    pub pads: Vec<Pad>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pad {
    pub pin: String,
    pub at_mm: P,
    pub size_mm: P,
    #[serde(default = "rect")]
    pub shape: String,
    #[serde(default)]
    pub drill_mm: f64,
    #[serde(default)]
    pub net: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trace {
    pub net: String,
    #[serde(default = "front")]
    pub layer: String,
    pub width_mm: f64,
    pub points_mm: Vec<P>,
}

impl Component {
    pub fn point(&self, [x, y]: P) -> P {
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        [self.at_mm[0] + x * c + y * s, self.at_mm[1] - x * s + y * c]
    }
}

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

fn name(value: &str, max: usize, what: &str) -> Result<(), String> {
    if !model::valid_name(value) || value.len() > max || value.contains(['\u{fffe}', '\u{ffff}']) {
        return Err(format!("invalid {what} (maximum {max} bytes)"));
    }
    Ok(())
}
fn distance(d: f64, min: f64, max: f64, label: &str) -> Result<(), String> {
    if (min..=max).contains(&d) {
        Ok(())
    } else {
        Err(format!("{label} must be {min}..{max} mm"))
    }
}
fn coord(p: P) -> Result<(), String> {
    if p.iter().all(|v| v.abs() <= 5000.) {
        Ok(())
    } else {
        Err("board coordinate exceeds ±5000 mm".into())
    }
}

pub(super) fn parse(mut v: Value) -> Result<Board, String> {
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
    let b: Board = serde_json::from_value(v).map_err(|e| format!("board: {e}"))?;
    if b.version != 1 {
        return Err("expected board version 1".into());
    }
    name(&b.name, 128, "board name")?;
    for d in b.size_mm {
        distance(d, 1., 2000., "board size")?;
    }
    distance(b.thickness_mm, 0.1, 20., "board thickness")?;
    distance(b.clearance_mm, 0., 50., "clearance")?;
    distance(b.edge_clearance_mm, 0., 50., "edge clearance")?;
    if b.holes.len() > 128
        || b.traces.len() > 512
        || b.components.iter().map(|c| c.pads.len()).sum::<usize>() > 1024
        || b.traces.iter().map(|t| t.points_mm.len()).sum::<usize>() > 4096
    {
        return Err("PCB exceeds 128 holes, 1024 pads, 512 traces or 4096 trace points".into());
    }
    let mut refs = HashSet::new();
    for c in &b.components {
        name(&c.reference, 32, "reference")?;
        if c.reference.contains('.') || !refs.insert(c.reference.to_ascii_lowercase()) {
            return Err(format!("duplicate reference or dot in {:?}", c.reference));
        }
        name(&c.footprint, 128, "footprint")?;
        name(&c.value, 128, "component value")?;
        coord(c.at_mm)?;
        model::parse_color(Some(&c.color))?;
        if c.rotation_deg.abs() > 36000. {
            return Err("rotation_deg exceeds 100 turns".into());
        }
        for d in c.body_mm {
            distance(d, 0.01, 2000., "body size")?;
        }
        let mut pins = HashSet::new();
        for pad in &c.pads {
            name(&pad.pin, 32, "pin")?;
            if pad.pin.contains('.') || !pins.insert(&pad.pin) {
                return Err(format!(
                    "{}: expected distinct pin labels without dots",
                    c.reference
                ));
            }
            if !pad.net.is_empty() {
                name(&pad.net, 96, "net")?;
            }
            coord(pad.at_mm)?;
            for d in pad.size_mm {
                distance(d, 0.02, 500., "pad size")?;
            }
            let [w, h] = pad.size_mm;
            if !matches!(pad.shape.as_str(), "rect" | "circle" | "oval")
                || (pad.shape == "circle" && (w - h).abs() > 1e-7)
            {
                return Err("expected rect, oval or equal-diameter circle pad".into());
            }
            if pad.drill_mm != 0. {
                distance(pad.drill_mm, 0.01, w.min(h) - 0.01, "plated drill")?;
            }
        }
    }
    for hole in &b.holes {
        coord(hole.at_mm)?;
        distance(hole.diameter_mm, 0.05, 1000., "hole diameter")?;
    }
    for t in &b.traces {
        name(&t.net, 96, "trace net")?;
        distance(t.width_mm, 0.02, 100., "trace width")?;
        if !matches!(t.layer.as_str(), "F.Cu" | "B.Cu") {
            return Err("trace layer must be F.Cu or B.Cu".into());
        }
        if t.points_mm.len() < 2
            || t.points_mm
                .windows(2)
                .any(|p| (p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1]) < 0.001)
        {
            return Err(
                "a trace needs at least two points with distinct consecutive positions".into(),
            );
        }
        for &p in &t.points_mm {
            coord(p)?;
        }
    }
    Ok(b)
}
