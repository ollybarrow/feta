//! All artifacts in a job derive from the same resolved routes and pin table.
use super::diagram;
use crate::{
    glb,
    operations::{output_directory, Fault},
    preview,
    session::Session,
};
use serde_json::{json, Value};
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

fn tables(dir: &Path, report: &Value) -> Result<(), Fault> {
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

pub(super) fn publish(
    dest: &Path,
    base: &Session,
    s: &Session,
    scene: &[u8],
    plan: &Value,
    report: &Value,
) -> Result<Value, Fault> {
    let parent = output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new wiring directory".into());
    }
    let temp = tempfile::Builder::new()
        .prefix(".feta-wiring-")
        .tempdir_in(parent)?;
    let folder = temp.path();
    fs::write(folder.join("scene.json"), scene)?;
    if !base.meshes().is_empty() {
        fs::write(
            folder.join("source.json"),
            serde_json::to_vec(&base.scene())?,
        )?;
    }
    fs::write(folder.join("plan.json"), serde_json::to_vec(plan)?)?;
    fs::write(folder.join("model.glb"), glb::packed(&s.meshes())?)?;
    fs::write(
        folder.join("preview.png"),
        preview::png(&s.meshes(), "iso", 768)?,
    )?;
    fs::write(
        folder.join("report.json"),
        serde_json::to_vec_pretty(report)?,
    )?;
    tables(folder, report)?;
    fs::write(folder.join("wiring.svg"), diagram::svg(report))?;
    let safe = report.to_string().replace('<', "\\u003c");
    let data = format!(r#"<script id="data" type="application/json">{safe}</script>"#);
    let html = include_str!("viewer.html").replacen("<!--DATA-->", &data, 1);
    fs::write(folder.join("wiring.html"), html)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        files.push(entry?.file_name().to_string_lossy().into_owned());
    }
    files.sort();
    if dest.try_exists()? {
        return Err("wiring destination appeared during build".into());
    }
    fs::rename(folder, dest)?;
    Ok(
        json!({"dir":dest,"files":files,"pass":report["pass"],"warnings":report["warnings"],
        "parts":report["parts"],"connectors":report["connectors"].as_array().unwrap().len(),
        "wires":report["wires"].as_array().unwrap().len(),"total_cut_mm":report["total_cut_mm"]}),
    )
}
