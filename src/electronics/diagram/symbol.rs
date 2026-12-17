use super::{escape, items, label, lines, name, Net, INK, SOFT};
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write};

pub(super) fn symbol(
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
