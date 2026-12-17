use super::{Board, P};
use crate::model;
use std::collections::HashSet;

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

pub(super) fn board(b: &Board) -> Result<(), String> {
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
    Ok(())
}
