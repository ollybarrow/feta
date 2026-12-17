//! Human-authored harness dimensions use millimetres. Native parts use metres.
mod resolve;

use crate::model::{self, math::V};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub version: u32,
    pub name: String,
    pub connectors: Vec<Mount>,
    #[serde(default)]
    pub auto_route: bool,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub ties: Vec<Tie>,
    #[serde(default)]
    pub trays: Vec<super::tray::Tray>,
    #[serde(default)]
    pub clearance_mm: f64,
    #[serde(default)]
    pub slack_percent: f64,
    #[serde(default)]
    pub allowance_mm: f64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Pins {
    Count(usize),
    Names(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mount {
    name: String,
    kind: String,
    at_mm: V,
    part: Option<String>,
    exit: V,
    up: Option<V>,
    pins: Pins,
    rows: Option<usize>,
    pitch_mm: Option<f64>,
    color: Option<String>,
    #[serde(default)]
    pub pin_nets: BTreeMap<String, String>,
}

/// A fully resolved connector in the world frame.
pub(super) struct Connector {
    pub name: String,
    pub kind: String,
    pub at_mm: V,
    pub exit: V,
    pub up: V,
    pub pins: Vec<String>,
    pub rows: usize,
    pub pitch_mm: f64,
    pub color: Option<String>,
    pub part: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Wire {
    pub name: String,
    pub net: Option<String>,
    pub from: String,
    pub to: String,
    pub color: Option<String>,
    pub awg: Option<u8>,
    pub diameter_mm: Option<f64>,
    #[serde(default)]
    pub via_mm: Vec<V>,
    pub auto_route: Option<bool>,
    pub sleeve: Option<super::sleeve::Sleeve>,
    pub lead_mm: Option<f64>,
    pub bend_mm: Option<f64>,
    pub slack_percent: Option<f64>,
    pub allowance_mm: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tie {
    pub name: String,
    pub wires: Vec<String>,
    pub at: f64,
    pub color: Option<String>,
    pub width_mm: Option<f64>,
}

const KINDS: [(&str, f64, &str); 6] = [
    ("plug", 2.54, "#ECEADC"),
    ("socket", 2.54, "#3C5063"),
    ("header", 2.54, "#242936"),
    ("terminal", 5.08, "#18725D"),
    ("splice", 5.08, "#474E57"),
    ("anchor", 2.54, "#8394A1"),
];

pub fn catalog() -> Value {
    let types: Vec<_> = KINDS
        .iter()
        .map(|(kind, pitch, color)| json!({"kind":kind,"pitch_mm":pitch,"color":color}))
        .collect();
    json!({"connectors":types,"units":"millimetres, Y up","guide":"docs/wiring.md",
           "example":include_str!("../../examples/wiring/lead.json").parse::<Value>().unwrap()})
}

fn label(value: &str, max: usize, field: &str) -> Result<(), String> {
    if !model::valid_name(value) || value.len() > max || value.contains(['\u{fffe}', '\u{ffff}']) {
        return Err(format!("expected a nonempty {field} up to {max} bytes without controls or surrounding whitespace"));
    }
    Ok(())
}

pub(super) fn point(v: V) -> Result<(), String> {
    if v.into_iter().all(|x| x.abs() <= 10_000_000.) {
        Ok(())
    } else {
        Err("position outside the wiring limit of ±10,000,000 mm".into())
    }
}

pub(super) fn range(value: f64, lo: f64, hi: f64, field: &str) -> Result<f64, String> {
    if (lo..=hi).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{field} must be {lo} to {hi}"))
    }
}

impl Plan {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("expected wiring plan version 1".into());
        }
        label(&self.name, 128, "plan name")?;
        if !(1..=128).contains(&self.connectors.len())
            || self.wires.len() > 256
            || self.ties.len() > 128
            || self.trays.len() > 128
        {
            return Err(
                "expected 1..128 connectors, at most 256 wires, 128 trays and 128 ties".into(),
            );
        }
        range(self.clearance_mm, 0., 1000., "clearance_mm")?;
        range(self.slack_percent, 0., 100., "slack_percent")?;
        range(self.allowance_mm, 0., 10000., "allowance_mm")?;
        let mut names = HashSet::new();
        for (name, kind) in self
            .connectors
            .iter()
            .map(|c| (&c.name, "connector"))
            .chain(self.wires.iter().map(|w| (&w.name, "wire")))
            .chain(self.ties.iter().map(|t| (&t.name, "tie")))
            .chain(self.trays.iter().map(|t| (&t.name, "tray")))
        {
            label(name, if kind == "connector" { 32 } else { 48 }, kind)?;
            if !names.insert(name) {
                return Err(format!("duplicate wiring name {name:?}"));
            }
        }
        for wire in &self.wires {
            if let Some(net) = &wire.net {
                label(net, 96, "net")?;
            }
            if wire.via_mm.len() > 64 {
                return Err(format!("wire {:?} exceeds 64 waypoints", wire.name));
            }
            for &p in &wire.via_mm {
                point(p)?;
            }
        }
        Ok(())
    }
}
