use super::{items, label, mm, rule, wrap, AMBER, INK, MUTED, TEAL};
use serde_json::Value;
use std::fmt::Write;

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

pub(super) fn wire_row(s: &mut String, y: usize, wire: &Value) -> usize {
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

pub(super) fn connector_rows(s: &mut String, mut y: usize, connector: &Value) -> usize {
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
