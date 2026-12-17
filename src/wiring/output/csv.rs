//! Export cut lists, pin assignments and bills of materials.
use crate::operations::Fault;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn number(v: &Value) -> String {
    v.as_f64().map(|x| format!("{x:.3}")).unwrap_or_default()
}

fn row(out: &mut String, cells: &[String]) {
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        // Prevent user labels becoming spreadsheet formulas.
        if cell.trim_start().starts_with(['=', '+', '-', '@']) {
            out.push('\'');
        }
        out.push_str(&cell.replace('"', "\"\""));
        out.push('"');
    }
    out.push_str("\r\n");
}

pub(super) fn tables(dir: &Path, report: &Value) -> Result<(), Fault> {
    let mut cuts=String::from("Wire,Net,From,To,Color,AWG,Outside diameter (mm),Route (mm),Slack (%),Allowance (mm),Cut (mm),Minimum bend radius (mm)\r\n");
    let mut pins = String::from("Connector,Type,Pin,Net,Wire\r\n");
    let mut bom = String::from("Category,Item,Color,Quantity,Unit\r\n");
    let mut stock: BTreeMap<(String, String, String), f64> = BTreeMap::new();
    for w in report["wires"].as_array().unwrap() {
        row(
            &mut cuts,
            &[
                text(&w["name"]),
                text(&w["net"]),
                text(&w["from"]),
                text(&w["to"]),
                text(&w["color"]),
                text(&w["awg"]),
                text(&w["diameter_mm"]),
                number(&w["route_mm"]),
                text(&w["slack_percent"]),
                text(&w["allowance_mm"]),
                number(&w["cut_mm"]),
                number(&w["min_bend_mm"]),
            ],
        );
        *stock
            .entry((
                text(&w["awg"]),
                text(&w["diameter_mm"]),
                text(&w["color"]).to_ascii_uppercase(),
            ))
            .or_default() += w["cut_mm"].as_f64().unwrap();
    }
    for ((awg, diameter, color), length) in stock {
        let gauge = if awg.is_empty() {
            String::new()
        } else {
            format!("{awg} AWG, ")
        };
        row(
            &mut bom,
            &[
                "Wire".into(),
                format!("{gauge}{diameter} mm OD"),
                color,
                format!("{length:.3}"),
                "mm".into(),
            ],
        );
    }
    for c in report["connectors"].as_array().unwrap() {
        let contacts = c["pins"].as_array().unwrap();
        for p in contacts {
            row(
                &mut pins,
                &[
                    text(&c["name"]),
                    text(&c["kind"]),
                    text(&p["name"]),
                    text(&p["net"]),
                    text(&p["wire"]),
                ],
            );
        }
        if c["kind"] != "anchor" {
            let item = format!(
                "{} · {}, {} pin(s), {} row(s), {} mm pitch",
                text(&c["name"]),
                text(&c["kind"]),
                contacts.len(),
                c["rows"],
                c["pitch_mm"]
            );
            row(
                &mut bom,
                &[
                    "Connector".into(),
                    item,
                    text(&c["color"]),
                    "1".into(),
                    "each".into(),
                ],
            );
        }
    }
    for t in report["ties"].as_array().unwrap() {
        let item = format!(
            "{} · {} mm wide, {} mm loop",
            text(&t["name"]),
            t["width_mm"],
            number(&t["length_mm"])
        );
        row(
            &mut bom,
            &[
                "Cable tie".into(),
                item,
                text(&t["color"]),
                "1".into(),
                "each".into(),
            ],
        );
    }
    for t in report["trays"].as_array().unwrap() {
        row(
            &mut bom,
            &[
                "Cable tray".into(),
                format!(
                    "{} · {} × {} mm, {} mm wall",
                    text(&t["name"]),
                    t["width_mm"],
                    t["height_mm"],
                    t["wall_mm"]
                ),
                text(&t["color"]),
                number(&t["length_mm"]),
                "mm".into(),
            ],
        );
    }
    for t in report["sleeves"].as_array().unwrap() {
        row(
            &mut bom,
            &[
                "Sleeve".into(),
                format!(
                    "{} · {} mm OD, {} mm wall",
                    text(&t["name"]),
                    number(&t["diameter_mm"]),
                    t["wall_mm"]
                ),
                text(&t["color"]),
                number(&t["length_mm"]),
                "mm".into(),
            ],
        );
    }
    fs::write(dir.join("cut-list.csv"), cuts)?;
    fs::write(dir.join("pinout.csv"), pins)?;
    fs::write(dir.join("bom.csv"), bom)?;
    Ok(())
}
