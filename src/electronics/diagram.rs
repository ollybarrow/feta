//! Logical schematic. Each package is a block symbol, with one labelled
//! terminal per pad. Repeated labels join the same logical net regardless
//! of the board's layer selection or the physical routing status.
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write};

const INK: &str = "#152f41";
const SOFT: &str = "#526772";
const SWATCHES: [&str; 8] = [
    "#006a5c", "#3159ae", "#b44419", "#7747a3", "#aa2c58", "#166789", "#865d08", "#436737",
];

fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn name(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

// The same artwork can be opened independently or embedded inside HTML.
fn escape(text: &str) -> String {
    text.replace(
        |c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'),
        "�",
    )
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;")
    .replace('"', "&quot;")
    .replace('\'', "&apos;")
}

fn lines(mut text: &str, width: usize) -> Vec<&str> {
    let mut v = vec![];
    loop {
        let mut n = 0;
        let Some((i, _)) = text.char_indices().find(|(_, c)| {
            n += if c.is_ascii() { 1 } else { 2 };
            n > width
        }) else {
            v.push(text);
            return v;
        };
        v.push(&text[..i]);
        text = &text[i..];
    }
}

fn label(out: &mut String, at: [usize; 2], size: usize, color: &str, bold: bool, text: &str) {
    let [x, y] = at;
    let weight = if bold { 700 } else { 400 };
    writeln!(out,r#"<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{color}">{}</text>"#,escape(text)).unwrap();
}

struct Net<'a> {
    color: &'static str,
    pads: Vec<(&'a str, &'a str)>,
}

fn nodes(plan: &Value) -> BTreeMap<&str, Net<'_>> {
    let mut nets: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for c in items(&plan["components"]) {
        for p in items(&c["pads"]) {
            let id = name(&p["net"]);
            if !id.is_empty() {
                nets.entry(id)
                    .or_default()
                    .push((name(&c["reference"]), name(&p["pin"])));
            }
        }
    }
    for t in items(&plan["traces"]) {
        let id = name(&t["net"]);
        if !id.is_empty() {
            nets.entry(id).or_default();
        }
    }
    nets.into_iter()
        .enumerate()
        .map(|(i, (k, pads))| {
            (
                k,
                Net {
                    pads,
                    color: SWATCHES[i % SWATCHES.len()],
                },
            )
        })
        .collect()
}

fn symbol(
    out: &mut String,
    c: &Value,
    nets: &BTreeMap<&str, Net<'_>>,
    x: usize,
    top: usize,
) -> usize {
    let id = escape(name(&c["reference"]));
    writeln!(
        out,
        r#"<g transform="translate({x} {top})" data-ref="{id}">"#
    )
    .unwrap();
    let mut pins = String::new();
    let mut at = 0;
    for p in items(&c["pads"]) {
        let net = name(&p["net"]);
        let pin = lines(name(&p["pin"]), 22);
        let labels = lines(net, 25);
        let h = pin.len().max(labels.len()) * 18 + 17;
        let y = at + h / 2;
        for (i, s) in pin.iter().enumerate() {
            label(
                &mut pins,
                [14, y + 14 + i * 18 - pin.len() * 9],
                14,
                INK,
                true,
                s,
            );
        }
        if let Some(node) = nets.get(net) {
            let color = node.color;
            let half = labels.len() * 9 + 4;
            let t = y - half;
            let height = half * 2;
            writeln!(
                pins,
                r##"<g data-net="{}" stroke="{color}" stroke-width="1.7" fill="white">
<path d="M240 {y}h54"/><circle cx="240" cy="{y}" r="3.7"/>
<path d="M294 {y}l12 -{half}h226v{height}H306Z" fill="{color}" fill-opacity=".055"/></g>"##,
                escape(net)
            )
            .unwrap();
            for (i, s) in labels.iter().enumerate() {
                label(&mut pins, [313, t + 18 + i * 18], 13, color, true, s);
            }
        } else {
            writeln!(pins,r#"<path d="M240 {y}h50m-6 -6l12 12m-12 0l12 -12" fill="none" stroke="{SOFT}" stroke-width="1.7"/>"#).unwrap();
            label(&mut pins, [310, y + 4], 13, SOFT, false, "Unassigned");
        }
        at += h;
    }
    let mut y = 26;
    for s in lines(name(&c["reference"]), 19) {
        label(out, [14, y], 17, INK, true, s);
        y += 21;
    }
    for s in lines(name(&c["value"]), 23) {
        label(out, [14, y], 14, SOFT, false, s);
        y += 19;
    }
    let h = y + at;
    writeln!(out,r##"<rect x="0" y="0" width="240" height="{h}" rx="3" stroke="{INK}" stroke-width="1.8" fill="#37699d" fill-opacity=".04"/>
<path d="M0 {y}h240" stroke="{INK}"/>
<g transform="translate(0 {y})">{pins}</g></g>"##).unwrap();
    top + h
}

pub(super) fn svg(plan: &Value) -> String {
    let nets = nodes(plan);
    let components = items(&plan["components"]);
    let mut drawing = String::from(
        r##"<g transform="translate(40 30)">
<path fill="#ce4b22" d="M0 7 14 0 28 7 14 14Z"/>
<path fill="#152f41" d="M0 11 14 18 28 11v4L14 22 0 15ZM0 19 14 26 28 19v4L14 30 0 23Z"/>
<text x="40" y="23" fill="#152f41" font-size="23" font-weight="700" font-family="sans-serif">Feta</text>
<path stroke="#b3c6ce" d="M107 3V28"/>
</g>"##,
    );
    label(&mut drawing, [170, 51], 15, SOFT, true, "LOGICAL SCHEMATIC");
    label(
        &mut drawing,
        [821, 51],
        14,
        SOFT,
        false,
        &format!("{} components  /  {} nets", components.len(), nets.len()),
    );
    let mut y = 102;
    for line in lines(name(&plan["name"]), 65) {
        label(&mut drawing, [40, y], 24, INK, true, line);
        y += 32;
    }
    label(
        &mut drawing,
        [40, y],
        14,
        SOFT,
        false,
        "Matching labels join the same net. Review physical connectivity in the board report.",
    );
    y += 28;
    for pair in components.chunks(2) {
        let mut bottom = y;
        for (i, c) in pair.iter().enumerate() {
            bottom = bottom.max(symbol(&mut drawing, c, &nets, 40 + 568 * i, y));
        }
        y = bottom + 26;
    }
    y += 19;
    label(&mut drawing, [40, y], 18, INK, true, "Net connections");
    y += 17;
    if nets.is_empty() {
        label(&mut drawing, [40, y + 21], 14, SOFT, false, "No named nets");
        y += 34;
    }
    for (net, node) in &nets {
        writeln!(
            drawing,
            r##"<g data-net="{}"><path d="M40 {y}h1100" stroke="#cedbe1"/>"##,
            escape(net)
        )
        .unwrap();
        let tags = lines(net, 25);
        let mut last = y + 23;
        for tag in tags {
            label(&mut drawing, [40, last], 14, node.color, true, tag);
            last += 19;
        }
        let terminals = if node.pads.is_empty() {
            "No pads".into()
        } else {
            node.pads
                .iter()
                .map(|(r, p)| format!("{r}.{p}"))
                .collect::<Vec<_>>()
                .join("    ")
        };
        let mut bottom = y + 23;
        for s in lines(&terminals, 89) {
            label(&mut drawing, [307, bottom], 14, INK, false, s);
            bottom += 19;
        }
        drawing.push_str("</g>");
        y = last.max(bottom);
    }
    let height = y + 26;
    let mm = height as f64 * 297. / 1180.;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="297mm" height="{mm:.2}mm" viewBox="0 0 1180 {height}" font-family="monospace" xml:space="preserve" role="img" aria-label="Logical schematic">
<rect width="1180" height="{height}" fill="white"/>
{drawing}</svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shows_logical_groups_and_escapes_labels() {
        let plan = json!({"name":"A <board>","components":[
            {"reference":"J1","value":"Power & data","pads":[{"pin":"A","net":"0V"},{"pin":"2","net":""}]},
            {"reference":"C1","value":"</text><script>","pads":[{"pin":"1","net":"0V"}]}],
            "traces":[{"net":"orphan"}]});
        let doc = svg(&plan);
        assert!(doc.contains("J1.A    C1.1"));
        assert!(doc.contains("Unassigned"));
        assert!(doc.contains("No pads"));
        assert!(doc.contains("Power &amp; data"));
        assert!(!doc.contains("<script>"));
        assert!(doc.contains("A &lt;board&gt;"));
    }

    #[test]
    fn wraps_multibyte_values_without_truncating() {
        let long = "αβ".repeat(60);
        let split = lines(&long, 13);
        assert_eq!(split.concat(), long);
        assert!(split.iter().all(|s| s.chars().count() <= 6));
        assert!(svg(&json!({})).contains("No named nets"));
    }
}
