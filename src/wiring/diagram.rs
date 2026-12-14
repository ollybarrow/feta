//! A vector connection sheet. The wire spans are symbolic, so lengths are
//! always explicit. Pin assignments follow the source order, including spares.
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

// Display a name and a second line of metadata, vertically centred.
struct Cell<'a> {
    main: Vec<&'a str>,
    sub: Vec<&'a str>,
}

impl<'a> Cell<'a> {
    fn new(main: &'a Value, sub: Option<&'a str>, columns: usize) -> Self {
        Self {
            main: wrap(main.as_str().unwrap_or("—"), columns),
            sub: sub.map(|t| wrap(t, columns)).unwrap_or_default(),
        }
    }

    fn height(&self) -> usize {
        18 * (self.main.len() + self.sub.len())
    }

    fn draw(&self, s: &mut String, x: usize, mid: usize, align: &str) {
        let mut y = mid + 14 - self.height() / 2;
        for line in &self.main {
            label(s, [x, y], align, (14, 700, INK), line);
            y += 18;
        }
        for line in &self.sub {
            label(s, [x, y], align, (13, 400, MUTED), line);
            y += 18;
        }
    }
}

fn wire_row(s: &mut String, y: usize, wire: &Value) -> usize {
    let wire_id = Cell::new(&wire["name"], wire["net"].as_str(), 20);
    let from = Cell::new(&wire["from"], None, 18);
    let to = Cell::new(&wire["to"], None, 18);
    let height = 22 + wire_id.height().max(from.height()).max(to.height()).max(36);
    let mid = y + height / 2;
    let color = wire["color"]
        .as_str()
        .filter(|c| {
            c.len() == 7
                && c.starts_with('#')
                && c.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
        })
        .unwrap_or("#888888");
    if !items(&wire["warnings"]).is_empty() {
        writeln!(
            s,
            r#"<rect x="40" y="{}" width="4" height="{}" fill="{AMBER}"/>"#,
            y + 6,
            height - 12
        )
        .unwrap();
    }
    wire_id.draw(s, 54, mid, "start");
    from.draw(s, 426, mid, "end");
    to.draw(s, 650, mid, "start");
    // The outline and hex code distinguish a white
    // jacket on white paper and preserve colours in monochrome copies.
    writeln!(
        s,
        r##"<g transform="translate(448 {})">
<rect x="0" y="-4" width="180" height="8" fill="{color}" stroke="#637989"/>
<g fill="white" stroke="{INK}" stroke-width="2"><circle r="6"/><circle cx="180" r="6"/></g></g>"##,
        mid - 6
    )
    .unwrap();
    label(s, [538, mid + 15], "middle", (12, 400, MUTED), color);
    if let Some(awg) = wire["awg"].as_u64() {
        label(
            s,
            [858, mid - 4],
            "start",
            (14, 700, INK),
            &format!("{awg} AWG"),
        );
    }
    let od = format!("Ø {}", mm(&wire["diameter_mm"]));
    label(
        s,
        [858, mid + if wire["awg"].is_null() { 5 } else { 14 }],
        "start",
        (13, 400, MUTED),
        &od,
    );
    label(
        s,
        [1020, mid + 5],
        "end",
        (14, 400, INK),
        &mm(&wire["route_mm"]),
    );
    label(
        s,
        [1126, mid + 5],
        "end",
        (15, 700, TEAL),
        &mm(&wire["cut_mm"]),
    );
    rule(s, y + height);
    y + height
}

fn connector_rows(s: &mut String, mut y: usize, connector: &Value) -> usize {
    let id = Cell::new(&connector["name"], connector["kind"].as_str(), 21);
    let pins = items(&connector["pins"]);
    // Start a fresh line for the second physical row, even when a long
    // first row needed several lines.
    let rows = if connector["rows"] == 2 { 2 } else { 1 };
    let count = pins.len().div_ceil(rows).max(1);
    let width = 880 / count.clamp(5, 8);
    for (row, chunk) in pins.chunks(count).flat_map(|r| r.chunks(8)).enumerate() {
        let cells: Vec<_> = chunk
            .iter()
            .map(|pin| {
                let mut cell = Cell::new(
                    &pin["name"],
                    Some(pin["net"].as_str().unwrap_or("Unused")),
                    (width - 22) / 9,
                );
                if pin["net"].is_string() && pin.get("wire").is_some_and(Value::is_null) {
                    cell.sub.push("No wire");
                }
                cell
            })
            .collect();
        let h = 20
            + cells
                .iter()
                .map(Cell::height)
                .max()
                .unwrap_or(0)
                .max(if row == 0 { id.height() } else { 0 });
        if row == 0 {
            id.draw(s, 54, y + h / 2, "start");
        }
        for (i, cell) in cells.into_iter().enumerate() {
            let x = 260 + i * width;
            writeln!(
                s,
                r##"<path d="M{x} {}v{}" stroke="#cfdae0"/>"##,
                y + 8,
                h - 16
            )
            .unwrap();
            cell.draw(s, x + 12, y + h / 2, "start");
        }
        y += h;
    }
    rule(s, y);
    y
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wire_and_pin_labels_remain_text() {
        let doc = svg(&json!({
            "name":"A & B",
            "pass":false,
            "total_cut_mm":21.5,
            "connectors":[{"name":"Jack","kind":"plug","pins":[
                {"name":"<P1>","net":"Rx","wire":null},{"name":"SPARE","net":null}
            ]}],
            "wires":[{"name":"</text><script>", "from":"J1.1","to":"J2.1","net":"Rx",
                "color":"#e09f22","awg":22,"diameter_mm":1.5,"route_mm":18,"cut_mm":21.5}]
        }));
        for expected in [
            "A &amp; B",
            "&lt;P1&gt;",
            "&lt;script&gt;",
            "1 wire   /   1 connector",
            "No wire",
            "Unused",
            "J1.1",
            "J2.1",
            "#e09f22",
            "22 AWG",
            "Ø 1.5",
            "21.5 mm total cut",
            "report.json",
        ] {
            assert!(doc.contains(expected), "{expected}");
        }
        assert!(!doc.contains("<script"));
        let mut reader = quick_xml::Reader::from_str(&doc);
        while reader.read_event().unwrap() != quick_xml::events::Event::Eof {}
    }

    #[test]
    fn wrapping_retains_long_unicode_identifiers_and_grows_the_row() {
        let name = "Únicode 1234 & connector端子".repeat(2);
        let wrapped = wrap(&name, 17);
        assert_eq!(wrapped.concat(), name);
        assert!(wrapped.len() > 1);
        for line in wrapped {
            assert!(
                line.chars()
                    .map(|c| if c.is_ascii() { 1 } else { 2 })
                    .sum::<usize>()
                    <= 17
            );
        }
        let mut s = String::new();
        let short = wire_row(&mut s, 0, &json!({"name":"W1","color":"url(#unsafe)"}));
        let long = wire_row(&mut s, 0, &json!({"name":name,"net":name}));
        assert!(long > short);
        assert!(!s.contains("url("));
        assert!(svg(&json!({"wires":[]})).contains("No wires defined"));
    }
}
