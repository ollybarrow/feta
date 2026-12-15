//! KiCad 8 two-layer board with embedded footprints. KiCad generates UUIDs
//! when opening the file. All variable strings are escaped quoted atoms.
use super::Result;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| "invalid string for KiCad export".into())
}

fn array(v: &Value) -> Result<&[Value]> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "expected array for KiCad export".into())
}

fn num(v: &Value) -> Result<f64> {
    v.as_f64()
        .filter(|f| f.is_finite() && f.abs() <= 1_000_000.)
        .ok_or_else(|| "number outside KiCad export range".into())
}

fn pair(v: &Value) -> Result<String> {
    Ok(format!("{:.6} {:.6}", num(&v[0])?, num(&v[1])?))
}

const LAYERS: &str = r#"  (layers
    (0 "F.Cu" signal) (31 "B.Cu" signal)
    (34 "B.Paste" user) (35 "F.Paste" user)
    (36 "B.SilkS" user "B.Silkscreen") (37 "F.SilkS" user "F.Silkscreen")
    (38 "B.Mask" user) (39 "F.Mask" user)
    (44 "Edge.Cuts" user)
    (46 "B.CrtYd" user "B.Courtyard") (47 "F.CrtYd" user "F.Courtyard")
    (48 "B.Fab" user) (49 "F.Fab" user)
  )"#;

fn property(out: &mut String, name: &str, value: &str) {
    writeln!(out,r#"    (property "{}" {} (at 0 0 0) (layer "F.Fab") (hide yes) (effects (font (size 1 1) (thickness 0.15))))"#,name,quote(value)).unwrap();
}

fn component(out: &mut String, c: &Value, nets: &BTreeMap<&str, usize>) -> Result<()> {
    let rot = num(&c["rotation_deg"])?;
    writeln!(
        out,
        r#"  (footprint {} (layer "F.Cu") (at {} {rot:.6})"#,
        quote(text(&c["footprint"])?),
        pair(&c["at_mm"])?
    )
    .unwrap();
    property(out, "Reference", text(&c["reference"])?);
    property(out, "Value", text(&c["value"])?);
    let body = &c["body_mm"];
    property(
        out,
        "FetaBodyMM",
        &format!("{} {} {}", num(&body[0])?, num(&body[1])?, num(&body[2])?),
    );
    property(out, "FetaColor", text(&c["color"])?);
    let w = num(&body[0])? / 2.;
    let h = num(&body[1])? / 2.;
    // Fabrication layer geometry stays off copper and solder mask.
    writeln!(out,r#"    (fp_rect (start -{w:.6} -{h:.6}) (end {w:.6} {h:.6}) (stroke (width 0.1) (type solid)) (fill none) (layer "F.Fab"))"#).unwrap();
    for pad in array(&c["pads"])? {
        let drill = num(&pad["drill_mm"])?;
        let (kind, layers) = if drill > 0. {
            ("thru_hole", r#""*.Cu" "*.Mask""#)
        } else {
            ("smd", r#""F.Cu" "F.Paste" "F.Mask""#)
        };
        let shape = text(&pad["shape"])?;
        if !matches!(shape, "rect" | "oval" | "circle") {
            return Err("unsupported KiCad pad shape".into());
        }
        write!(
            out,
            "    (pad {} {kind} {shape} (at {} {rot:.6}) (size {})",
            quote(text(&pad["pin"])?),
            pair(&pad["at_mm"])?,
            pair(&pad["size_mm"])?
        )
        .unwrap();
        if drill > 0. {
            write!(out, " (drill {drill:.6})").unwrap();
        }
        write!(out, " (layers {layers})").unwrap();
        let net = text(&pad["net"])?;
        if !net.is_empty() {
            write!(out, " (net {} {})", nets[net], quote(net)).unwrap();
        }
        out.push_str(")\n");
    }
    out.push_str("  )\n");
    Ok(())
}

pub(super) fn board(plan: &Value) -> Result<String> {
    let parts = array(&plan["components"])?;
    let traces = array(&plan["traces"])?;
    let holes = array(&plan["holes"])?;
    let mut names = BTreeSet::from([""]);
    for c in parts {
        for p in array(&c["pads"])? {
            names.insert(text(&p["net"])?);
        }
    }
    for t in traces {
        names.insert(text(&t["net"])?);
    }
    let mut out = format!(
        r#"(kicad_pcb (version 20240108) (generator "feta")
  (general (thickness {:.6}))
  (paper "A4")
  (title_block (title {}))
{LAYERS}
"#,
        num(&plan["thickness_mm"])?,
        quote(text(&plan["name"])?)
    );
    for (key, field) in super::BOARD_PROPERTIES {
        if let Some(value) = plan.get(field) {
            writeln!(out, r#"  (property "{key}" "{}")"#, num(value)?).unwrap();
        }
    }
    let mut nets = BTreeMap::new();
    for (id, name) in names.into_iter().enumerate() {
        writeln!(out, "  (net {id} {})", quote(name)).unwrap();
        nets.insert(name, id);
    }
    for c in parts {
        component(&mut out, c, &nets)?;
    }
    let mut existing: BTreeSet<_> = parts
        .iter()
        .filter_map(|c| c["reference"].as_str().map(str::to_ascii_uppercase))
        .collect();
    let mut index = 0;
    for hole in holes {
        let reference = loop {
            index += 1;
            let name = format!("MH{index}");
            if existing.insert(name.clone()) {
                break name;
            }
        };
        let d = num(&hole["diameter_mm"])?;
        writeln!(
            out,
            r#"  (footprint "MountingHole" (layer "F.Cu") (at {})"#,
            pair(&hole["at_mm"])?
        )
        .unwrap();
        property(&mut out, "Reference", &reference);
        property(&mut out, "Value", "MountingHole");
        writeln!(out,r#"    (attr exclude_from_pos_files exclude_from_bom)
    (pad "" np_thru_hole circle (at 0 0) (size {d:.6} {d:.6}) (drill {d:.6}) (layers "*.Cu" "*.Mask"))
  )"#).unwrap();
    }
    writeln!(out,r#"  (gr_rect (start 0 0) (end {}) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts"))"#,pair(&plan["size_mm"])?).unwrap();
    for t in traces {
        let id = nets[text(&t["net"])?];
        let layer = quote(text(&t["layer"])?);
        let width = num(&t["width_mm"])?;
        for pair_xy in array(&t["points_mm"])?.windows(2) {
            let a = pair(&pair_xy[0])?;
            let b = pair(&pair_xy[1])?;
            if a == b {
                return Err("KiCad track endpoints coincide at nanometre precision".into());
            }
            writeln!(
                out,
                "  (segment (start {a}) (end {b}) (width {width:.6}) (layer {layer}) (net {id}))"
            )
            .unwrap();
        }
    }
    out.push_str(")\n");
    Ok(out)
}
