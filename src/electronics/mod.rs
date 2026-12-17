//! Embedded two-layer PCB models, electrical connectivity and interchange.
mod checks;
mod diagram;
mod geometry;
mod kicad;
mod spec;
mod template;

use crate::{model::Scene, session::Session};
pub(crate) use geometry::drilled_panel;
use serde_json::{json, Value};
pub use spec::catalog;
use std::{fs, path::Path};

pub fn import(bytes: &[u8]) -> Result<Value, String> {
    kicad::import(bytes)
}

pub(crate) fn solve(base: &Session, plan: Value) -> Result<(Scene, Value, Value), String> {
    let board = spec::parse(plan)?;
    let plan = json!(&board);
    let mut report = checks::check(&plan)?;
    let mut scene = base.scene();
    scene.name = board.name.clone();
    let parts = geometry::geometry(&board)?;
    let members: Vec<_> = parts.iter().map(|p| p.name.clone()).collect();
    let groups = json!({"Board assembly":members});
    scene.parts.extend(parts);
    let mut ports = vec![];
    for c in &board.components {
        if !c.footprint.starts_with("Header_1x") || !(1..=32).contains(&c.pads.len()) {
            continue;
        }
        let (s, cos) = c.rotation_deg.to_radians().sin_cos();
        let pins: Vec<_> = c.pads.iter().map(|p| &p.pin).collect();
        let nets: std::collections::BTreeMap<_, _> = c
            .pads
            .iter()
            .filter(|p| !p.net.is_empty())
            .map(|p| (&p.pin, &p.net))
            .collect();
        let pitch = if c.pads.len() > 1 {
            c.pads[1].at_mm[0] - c.pads[0].at_mm[0]
        } else {
            2.54
        };
        if !(0.5..=100.).contains(&pitch)
            || c.pads.iter().enumerate().any(|(i, p)| {
                p.at_mm[1].abs() > 1e-5
                    || (p.at_mm[0] - (i as f64 - (c.pads.len() - 1) as f64 / 2.) * pitch).abs()
                        > 1e-5
            })
        {
            continue;
        }
        ports.push(
            json!({"name":c.reference,"kind":"anchor","part":format!("{} contacts",c.reference),
            "at_mm":[0.,(c.body_mm[2]+6.05+board.thickness_mm+1.)/2.,0.],
            "exit":[0,1,0],"up":[-s,0.,-cos],"pins":pins,"pitch_mm":pitch,"pin_nets":nets}),
        );
    }
    report["name"] = json!(board.name);
    report["groups"] = groups;
    report["ports"] = json!(ports);
    report["components"] = json!(board.components.len());
    report["trace_length_mm"] = json!(board
        .traces
        .iter()
        .flat_map(|t| t.points_mm.windows(2))
        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
        .sum::<f64>());
    Ok((scene, report, plan))
}

fn cell(s: &str) -> String {
    let guard = if s.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", s.replace('"', "\"\""))
}

pub(crate) fn write(
    dir: &Path,
    plan: &Value,
    report: &Value,
) -> Result<(), crate::operations::Fault> {
    let schematic = diagram::svg(plan);
    fs::write(dir.join("schematic.svg"), &schematic)?;
    fs::write(dir.join("board.kicad_pcb"), kicad::export(plan)?)?;
    fs::write(
        dir.join("groups.json"),
        serde_json::to_vec_pretty(&report["groups"])?,
    )?;
    fs::write(
        dir.join("ports.json"),
        serde_json::to_vec_pretty(&report["ports"])?,
    )?;
    fs::write(
        dir.join("netlist.json"),
        serde_json::to_vec_pretty(&report["nets"])?,
    )?;
    let mut bom = "Reference,Value,Footprint,X (mm),Y (mm),Angle (deg),Pads\r\n".to_owned();
    for c in plan["components"].as_array().unwrap() {
        use std::fmt::Write;
        write!(
            bom,
            "{},{},{},{},{},{},{}\r\n",
            cell(c["reference"].as_str().unwrap()),
            cell(c["value"].as_str().unwrap()),
            cell(c["footprint"].as_str().unwrap()),
            c["at_mm"][0],
            c["at_mm"][1],
            c["rotation_deg"],
            c["pads"].as_array().unwrap().len()
        )
        .unwrap();
    }
    fs::write(dir.join("bom.csv"), bom)?;
    let data = json!({"plan":plan,"report":report})
        .to_string()
        .replace('<', "\\u003c");
    let tag = format!(r#"<script type="application/json" id="data">{data}</script>"#);
    let viewer = template::HTML
        .replacen("<!--SCHEMATIC-->", &schematic, 1)
        .replacen("<!--DATA-->", &tag, 1);
    fs::write(dir.join("board.html"), viewer)?;
    Ok(())
}
