//! PCB connectivity follows physical contact on a shared copper layer.
//! Net names alone never establish a connection.
mod geometry;
#[cfg(test)]
mod tests;

use crate::model::Sets;
use geometry::{Frame, Shape};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const FRONT: u8 = 1;
const BACK: u8 = 2;
const BOTH: u8 = FRONT | BACK;
const EPS: f64 = 1e-7;
const MAX_FEATURES: usize = 8192;
const MAX_PAIRS: usize = 4_000_000;
const MAX_WARNINGS: usize = 128;

#[derive(Default)]
struct Findings {
    count: usize,
    messages: Vec<String>,
}

impl Findings {
    fn warn(&mut self, message: impl FnOnce() -> String) {
        self.count += 1;
        if self.count <= MAX_WARNINGS {
            self.messages.push(message());
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Body,
    Hole,
    Drill,
    Pad,
    Track,
}

struct Feature<'a> {
    label: String,
    kind: Kind,
    net: &'a str,
    layers: u8,
    shape: Shape,
    bounds: [[f64; 2]; 2],
}

impl<'a> Feature<'a> {
    fn new(label: String, kind: Kind, net: &'a str, layers: u8, shape: Shape) -> Self {
        Self {
            label,
            kind,
            net,
            layers,
            shape,
            bounds: shape.bounds(),
        }
    }

    fn edge(&self, [width, height]: [f64; 2]) -> f64 {
        let [[x, y], [right, bottom]] = self.bounds;
        x.min(y).min(width - right).min(height - bottom)
    }

    fn copper(&self) -> bool {
        matches!(self.kind, Kind::Pad | Kind::Track)
    }
}

fn pair(v: &Value) -> Result<[f64; 2], String> {
    Ok([number(&v[0])?, number(&v[1])?])
}
fn number(v: &Value) -> Result<f64, String> {
    v.as_f64()
        .ok_or_else(|| "expected a numeric PCB dimension".to_owned())
}
fn list(v: &Value) -> Result<&[Value], String> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "expected a PCB array".to_owned())
}
fn text(v: &Value) -> Result<&str, String> {
    v.as_str().ok_or_else(|| "expected a PCB label".to_owned())
}

fn features<'a>(plan: &'a Value, findings: &mut Findings) -> Result<Vec<Feature<'a>>, String> {
    let mut items = vec![];
    let mut add = |item| -> Result<(), String> {
        if items.len() >= MAX_FEATURES {
            return Err(
                "PCB checks support at most 8192 bodies, pads, drill holes and segments combined"
                    .into(),
            );
        }
        items.push(item);
        Ok(())
    };
    for c in list(&plan["components"])? {
        let reference = text(&c["reference"])?;
        let frame = Frame::new(pair(&c["at_mm"])?, number(&c["rotation_deg"])?);
        let size = pair(&c["body_mm"])?;
        if size[0] > 0. && size[1] > 0. {
            add(Feature::new(
                reference.into(),
                Kind::Body,
                "",
                FRONT,
                frame.land(size, false),
            ))?;
        }
        for p in list(&c["pads"])? {
            let label = format!("{reference}.{}", text(&p["pin"])?);
            let net = text(&p["net"])?;
            let pad = frame.offset(pair(&p["at_mm"])?);
            let drill = number(&p["drill_mm"])?;
            let size = pair(&p["size_mm"])?;
            if drill > 0. {
                if drill + EPS >= size[0].min(size[1]) {
                    findings.warn(|| format!("{label} has no annular copper around its drill."));
                }
                add(Feature::new(
                    format!("drill at {label}"),
                    Kind::Drill,
                    "",
                    BOTH,
                    pad.land([drill; 2], true),
                ))?;
            }
            let layers = if drill > 0. { BOTH } else { FRONT };
            add(Feature::new(
                label,
                Kind::Pad,
                net,
                layers,
                pad.land(size, p["shape"] != "rect"),
            ))?;
        }
    }
    for (index, track) in list(&plan["traces"])?.iter().enumerate() {
        let layer = if track["layer"] == "B.Cu" {
            BACK
        } else {
            FRONT
        };
        let net = text(&track["net"])?;
        let width = number(&track["width_mm"])?;
        for (segment, points) in list(&track["points_mm"])?.windows(2).enumerate() {
            let shape = Shape::trace(pair(&points[0])?, pair(&points[1])?, width)?;
            let id = format!("trace {} segment {}", index + 1, segment + 1);
            add(Feature::new(id, Kind::Track, net, layer, shape))?;
        }
    }
    for (index, hole) in list(&plan["holes"])?.iter().enumerate() {
        let frame = Frame::new(pair(&hole["at_mm"])?, 0.);
        let circle = frame.land([number(&hole["diameter_mm"])?; 2], true);
        add(Feature::new(
            format!("hole {}", index + 1),
            Kind::Hole,
            "",
            BOTH,
            circle,
        ))?;
    }
    Ok(items)
}

fn contacts(items: &[Feature<'_>], clearance: f64, issues: &mut Findings) -> Result<Sets, String> {
    let mut sets = Sets::new(items.len());
    let mut order: Vec<_> = (0..items.len()).collect();
    order.sort_by(|&i, &j| items[i].bounds[0][0].total_cmp(&items[j].bounds[0][0]));
    let mut budget = MAX_PAIRS;
    for (k, &i) in order.iter().enumerate() {
        let a = &items[i];
        for &j in &order[k + 1..] {
            let b = &items[j];
            if b.bounds[0][0] > a.bounds[1][0] + clearance + EPS {
                break;
            }
            budget = budget
                .checked_sub(1)
                .ok_or("PCB geometry exceeds the four million candidate pair budget")?;
            if a.layers & b.layers == 0
                || a.bounds[0][1] > b.bounds[1][1] + clearance + EPS
                || b.bounds[0][1] > a.bounds[1][1] + clearance + EPS
            {
                continue;
            }
            if a.kind == Kind::Body || b.kind == Kind::Body {
                if a.kind == b.kind && a.shape.gap(b.shape) < -EPS {
                    issues
                        .warn(|| format!("Component bodies {} and {} overlap.", a.label, b.label));
                }
                continue;
            }
            if a.copper() && b.copper() {
                let gap = a.shape.gap(b.shape);
                if !a.net.is_empty() && a.net == b.net {
                    if gap <= EPS {
                        sets.join(i as u32, j as u32);
                    }
                } else if gap <= EPS {
                    issues.warn(|| {
                        format!(
                            "Copper short between {} ({:?}) and {} ({:?}).",
                            a.label, a.net, b.label, b.net
                        )
                    });
                } else if gap + EPS < clearance {
                    issues.warn(|| {
                        format!(
                            "Copper clearance between {} and {} is {gap:.4} mm, below {clearance} mm.",
                            a.label, b.label
                        )
                    });
                }
                continue;
            }
            // The surrounding through pad already covers drill-to-copper
            // spacing. Surface traces can terminate at their own drill.
            if (a.kind == Kind::Drill && b.copper()) || (b.kind == Kind::Drill && a.copper()) {
                continue;
            }
            let gap = a.shape.gap(b.shape);
            if gap <= EPS || gap + EPS < clearance {
                issues.warn(|| {
                    format!(
                        "Drill clearance violation between {} and {} ({gap:.4} mm).",
                        a.label, b.label
                    )
                });
            }
        }
    }
    Ok(sets)
}

fn connectivity(items: &[Feature<'_>], mut sets: Sets, issues: &mut Findings) -> Vec<Value> {
    let mut groups: BTreeMap<&str, BTreeMap<u32, Vec<&Feature<'_>>>> = BTreeMap::new();
    for (i, feature) in items.iter().enumerate() {
        if !feature.net.is_empty() {
            groups
                .entry(feature.net)
                .or_default()
                .entry(sets.root(i as u32))
                .or_default()
                .push(feature);
        }
    }
    let mut nets = Vec::new();
    for (name, islands) in groups {
        let mut pads = vec![];
        let mut isolated = 0;
        let mut connected_groups = vec![];
        for group in islands.values() {
            let names: Vec<_> = group
                .iter()
                .filter(|f| f.kind == Kind::Pad)
                .map(|f| &f.label)
                .collect();
            if names.is_empty() {
                isolated += 1;
                issues.warn(|| {
                    format!(
                        "Net {name:?} has isolated copper at {} with no pad.",
                        group[0].label
                    )
                });
            } else {
                pads.extend_from_slice(&names);
                connected_groups.push(names);
            }
        }
        if connected_groups.len() > 1 {
            issues.warn(|| {
                format!(
                    "Net {name:?} has {} disconnected pad groups.",
                    connected_groups.len()
                )
            });
        }
        nets.push(
            json!({"name":name,"pads":pads,"connected":islands.len()==1 && isolated==0,
            "groups":connected_groups,"isolated_copper":isolated}),
        );
    }
    nets
}

/// Input is a normalized board with explicit layer names and dimensions.
pub(super) fn check(plan: &Value) -> Result<Value, String> {
    let mut issues = Findings::default();
    let size = pair(&plan["size_mm"])?;
    let clearance = number(&plan["clearance_mm"])?;
    let edge = number(&plan["edge_clearance_mm"])?;
    let items = features(plan, &mut issues)?;
    for item in &items {
        if item.kind == Kind::Drill {
            continue;
        }
        let gap = item.edge(size);
        let minimum = if item.kind == Kind::Body { 0. } else { edge };
        if gap + EPS < minimum {
            issues.warn(|| {
                format!(
                    "{} has {gap:.4} mm board edge clearance, below {minimum} mm.",
                    item.label
                )
            });
        }
    }
    let sets = contacts(&items, clearance, &mut issues)?;
    let nets = connectivity(&items, sets, &mut issues);
    if issues.count > MAX_WARNINGS {
        issues.messages.push(format!(
            "{} additional PCB warnings omitted.",
            issues.count - MAX_WARNINGS
        ));
    }
    Ok(
        json!({"pass":issues.count==0,"warnings":issues.messages,"violation_count":issues.count,
        "nets":nets,"clearance_mm":clearance,"edge_clearance_mm":edge}),
    )
}
