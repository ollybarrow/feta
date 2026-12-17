//! A vector connection sheet. The wire spans are symbolic, so lengths are
//! always explicit. Pin assignments follow the source order, including spares.
mod rows;
#[cfg(test)]
mod tests;

use rows::{connector_rows, wire_row};
use serde_json::Value;
use std::fmt::Write;

const INK: &str = "#152f41";
const MUTED: &str = "#466174";
const TEAL: &str = "#006963";
const AMBER: &str = "#a74311";

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn xml(value: &str) -> String {
    value
        .replace(
            |c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'),
            "�",
        )
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

// Keep text readable when printed. Size the row to its longest cell instead
// of clipping pin identifiers or shrinking the font. Allow two columns for
// non-ASCII characters in case the monospace font falls back to a wider one.
fn wrap(mut value: &str, columns: usize) -> Vec<&str> {
    let mut out = vec![];
    while value.len() > columns {
        let mut left = columns;
        let Some((end, _)) = value.char_indices().find(|&(_, c)| {
            let width = if c.is_ascii() { 1 } else { 2 };
            if width > left {
                return true;
            }
            left -= width;
            false
        }) else {
            break;
        };
        // Keep words intact when possible, and never discard a separator.
        let split = value[..end]
            .rfind(' ')
            .filter(|&i| i >= end / 2)
            .map_or(end, |i| i + 1);
        out.push(&value[..split]);
        value = &value[split..];
    }
    out.push(value);
    out
}

fn mm(value: &Value) -> String {
    let Some(v) = value.as_f64() else {
        return "—".into();
    };
    if v >= 100_000. || (v > 0. && v < 0.001) {
        return format!("{v:.2e}");
    }
    format!("{v:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

fn label(s: &mut String, at: [usize; 2], align: &str, style: (usize, u16, &str), text: &str) {
    let [x, y] = at;
    let (size, weight, color) = style;
    writeln!(s, r#"<text x="{x}" y="{y}" text-anchor="{align}" font-size="{size}" font-weight="{weight}" fill="{color}">{}</text>"#, xml(text)).unwrap();
}

fn rule(s: &mut String, y: usize) {
    writeln!(s, r##"<path d="M40 {y}h1100" stroke="#cedbe1"/>"##).unwrap();
}

pub(super) fn svg(report: &Value) -> String {
    let title = report["name"].as_str().unwrap_or("Wiring");
    let wires = items(&report["wires"]);
    let connectors = items(&report["connectors"]);
    let mut s = String::from(
        r##"<g transform="translate(40 30)">
<path fill="#d44f23" d="M0 7 14 0 28 7 14 14Z"/>
<path fill="#152f41" d="M0 11 14 18 28 11v4L14 22 0 15ZM0 19 14 26 28 19v4L14 30 0 23Z"/>
<text x="40" y="23" fill="#152f41" font-size="23" font-weight="700" font-family="sans-serif">Feta</text>
<path stroke="#b3c6ce" d="M107 3V28"/>
</g>
"##,
    );
    label(
        &mut s,
        [170, 51],
        "start",
        (15, 700, MUTED),
        "WIRING DIAGRAM",
    );
    label(
        &mut s,
        [1140, 51],
        "end",
        (14, 400, MUTED),
        "DIMENSIONS IN mm",
    );
    let mut y = 100;
    for line in wrap(title, 68) {
        label(&mut s, [40, y], "start", (24, 700, INK), line);
        y += 31;
    }
    let count = |n, unit| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    let summary = format!(
        "{}   /   {}   /   {} mm total cut",
        count(wires.len(), "wire"),
        count(connectors.len(), "connector"),
        mm(&report["total_cut_mm"])
    );
    label(&mut s, [40, y], "start", (15, 400, MUTED), &summary);
    if report["pass"] == false || !items(&report["warnings"]).is_empty() {
        label(
            &mut s,
            [1140, y],
            "end",
            (14, 700, AMBER),
            "Review warnings in report.json",
        );
    }
    y += 22;
    writeln!(
        s,
        r##"<rect x="40" y="{y}" width="1100" height="38" fill="#eaf1f4"/>"##
    )
    .unwrap();
    for (x, align, heading) in [
        (54, "start", "WIRE / NET"),
        (426, "end", "FROM"),
        (538, "middle", "JACKET"),
        (650, "start", "TO"),
        (858, "start", "SIZE"),
        (1020, "end", "ROUTE"),
        (1126, "end", "CUT"),
    ] {
        label(&mut s, [x, y + 24], align, (14, 700, INK), heading);
    }
    y += 38;
    if wires.is_empty() {
        label(
            &mut s,
            [54, y + 30],
            "start",
            (14, 400, MUTED),
            "No wires defined",
        );
        y += 50;
        rule(&mut s, y);
    }
    for wire in wires {
        y = wire_row(&mut s, y, wire);
    }
    y += 46;
    label(&mut s, [40, y], "start", (19, 700, INK), "Pin assignments");
    label(
        &mut s,
        [1140, y],
        "end",
        (13, 400, MUTED),
        "Pin names above nets, in listed order",
    );
    y += 17;
    rule(&mut s, y);
    for c in connectors {
        y = connector_rows(&mut s, y, c);
    }
    y += 36;
    // Constant paper width lets long harnesses be printed as a strip.
    let height_mm = y as f64 * 297. / 1180.;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="297mm" height="{height_mm:.3}mm" viewBox="0 0 1180 {y}" font-family="DejaVu Sans Mono, Liberation Mono, monospace" xml:space="preserve">
<title>{} — wiring diagram</title>
<rect width="1180" height="{y}" fill="white"/>
{s}</svg>
"#,
        xml(title)
    )
}
