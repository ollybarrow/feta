use serde_json::Value;
use std::fmt::Write;

// Escape punctuation and line breaks in user-controlled part names.
fn name(v: &Value) -> String {
    let mut out = String::new();
    for c in v.as_str().unwrap_or("?").chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

pub(super) fn instructions(report: &Value) -> String {
    let anchor = name(&report["anchor"]);
    let mut text = format!("# Disassembly review\n\nKeep **{anchor}** fixed. Directions use the source scene axes. Distances are in millimetres.\n\n");
    if report["pass"] != true {
        text.push_str("## Blocked\n\nNo complete sequence was found. Review the constraints and clearance diagnostics in `report.json` before changing the rules.\n\n");
        for row in report["blocked"].as_array().into_iter().flatten() {
            writeln!(text, "- {}", name(&row["part"])).unwrap();
        }
        return text;
    }

    text.push_str("Open `viewer.html` to inspect the sequence. Check tool access, joints, wiring and supports before working on a physical assembly. The distances describe the exploded layout.\n\n## Removal order\n\n");
    let mut count = 0;
    for step in report["steps"].as_array().into_iter().flatten() {
        count += 1;
        let fastener = if step["fastener"] == true {
            "fastener "
        } else {
            ""
        };
        writeln!(
            text,
            "{count}. Move {fastener}**{}** along `{}` by {:.3} mm.",
            name(&step["part"]),
            step["direction"].as_str().unwrap_or("?"),
            step["distanceMm"].as_f64().unwrap_or_default()
        )
        .unwrap();
    }
    if count == 0 {
        text.push_str("No moving parts.\n");
    } else {
        text.push_str("\nFor reassembly, review the steps in reverse order and reverse each direction. Check fastener specifications separately.\n");
    }
    text
}
