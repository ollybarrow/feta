//! Pin identity is independent of colour and geometric crossings. Only
//! explicit wires and the common contacts of a splice join two nodes.
use super::{spec::Plan, Connector};
use crate::model::{math::V, Sets};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) struct Pin {
    pub connector: usize,
    pub position: V,
    path: String,
    connected: Option<String>,
    declared: Option<String>,
    pub net: Option<String>,
}

pub(super) struct Netlist {
    indices: BTreeMap<String, usize>,
    pub pins: Vec<Pin>,
    pub links: Vec<(usize, usize)>,
    pub nets: Value,
    pub warnings: Vec<String>,
}

fn declare(
    names: &mut BTreeMap<u32, String>,
    node: u32,
    label: &str,
    at: &str,
) -> Result<(), String> {
    if let Some(old) = names.insert(node, label.to_owned()) {
        if old != label {
            return Err(format!(
                "conflicting nets {old:?} and {label:?} connected at {at}"
            ));
        }
    }
    Ok(())
}

impl Netlist {
    pub fn build(
        plan: &Plan,
        connectors: &[Connector],
        positions: Vec<Vec<V>>,
    ) -> Result<Self, String> {
        let mut pins = vec![];
        let mut indices = BTreeMap::new();
        let mut components = Sets::new(positions.iter().map(Vec::len).sum());
        for (index, (c, coords)) in connectors.iter().zip(positions).enumerate() {
            let start = pins.len() as u32;
            for (name, position) in c.pins.iter().zip(coords) {
                let path = format!("{}.{name}", c.name);
                indices.insert(path.clone(), pins.len());
                if c.kind == "splice" {
                    components.join(start, pins.len() as u32);
                }
                pins.push(Pin {
                    connector: index,
                    path,
                    position,
                    connected: None,
                    net: None,
                    declared: plan.connectors[index].pin_nets.get(name).cloned(),
                });
            }
        }
        let mut links = vec![];
        for wire in &plan.wires {
            let resolve = |path: &str| {
                indices.get(path).copied().ok_or_else(|| {
                    format!(
                        "wire {:?}: unknown endpoint {path:?}, use connector.pin",
                        wire.name
                    )
                })
            };
            let a = resolve(&wire.from)?;
            let b = resolve(&wire.to)?;
            if a == b {
                return Err(format!("wire {:?} connects a pin to itself", wire.name));
            }
            for i in [a, b] {
                let pin = &mut pins[i];
                if let Some(other) = pin.connected.replace(wire.name.clone()) {
                    return Err(format!(
                        "pin {} already used by {other:?}. Use a splice for a branch.",
                        pin.path
                    ));
                }
            }
            components.join(a as u32, b as u32);
            links.push((a, b));
        }
        let mut warnings = vec![];
        let mut labels = BTreeMap::new();
        for (i, pin) in pins.iter().enumerate() {
            if let Some(expected) = &pin.declared {
                declare(&mut labels, components.root(i as u32), expected, &pin.path)?;
                if pin.connected.is_none() {
                    warnings.push(format!(
                        "{} expects {expected:?} but has no wire.",
                        pin.path
                    ));
                }
            }
        }
        for (wire, &(a, _)) in plan.wires.iter().zip(&links) {
            if let Some(net) = &wire.net {
                declare(&mut labels, components.root(a as u32), net, &wire.name)?;
            }
        }
        for (wire, &(a, _)) in plan.wires.iter().zip(&links) {
            labels
                .entry(components.root(a as u32))
                .or_insert_with(|| wire.name.clone());
        }
        let mut net_pins: BTreeMap<&str, BTreeMap<u32, Vec<&str>>> = BTreeMap::new();
        for (i, pin) in pins.iter_mut().enumerate() {
            let node = components.root(i as u32);
            if let Some(net) = labels.get(&node) {
                pin.net = Some(net.clone());
                net_pins
                    .entry(net)
                    .or_default()
                    .entry(node)
                    .or_default()
                    .push(&pin.path);
            }
        }
        let mut nets = vec![];
        for (name, groups) in net_pins {
            if groups.len() > 1 {
                warnings.push(format!(
                    "Net {name:?} has {} disconnected groups.",
                    groups.len()
                ));
            }
            nets.push(json!({"name":name,"groups":groups.into_values().collect::<Vec<_>>()}));
        }
        Ok(Self {
            indices,
            pins,
            links,
            nets: json!(nets),
            warnings,
        })
    }

    pub fn connectors(&self, connectors: &[Connector]) -> Vec<Value> {
        connectors
            .iter()
            .map(|c| {
                let pins: Vec<_> = c
                    .pins
                    .iter()
                    .map(|name| {
                        let pin = &self.pins[self.indices[&format!("{}.{name}", c.name)]];
                        json!({"name":name,"at_mm":pin.position,"net":pin.net,"wire":pin.connected})
                    })
                    .collect();
                json!({"name":c.name,"kind":c.kind,"color":c.color,"at_mm":c.at_mm,"part":c.part,
                "exit":c.exit,"up":c.up,"pitch_mm":c.pitch_mm,"rows":c.rows,"pins":pins})
            })
            .collect()
    }
}
