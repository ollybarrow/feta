use super::{key, Deserialize, Graph, Result};

#[derive(Deserialize)]
pub(super) struct Wiring {
    connectors: Vec<Connector>,
    #[serde(default)]
    wires: Vec<Wire>,
    #[serde(default)]
    ties: Vec<Tie>,
}

#[derive(Deserialize)]
struct Connector {
    name: String,
    part: Option<String>,
}

#[derive(Deserialize)]
struct Wire {
    name: String,
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct Tie {
    name: String,
    wires: Vec<String>,
}

impl Wiring {
    pub(super) fn register(self, graph: &mut Graph) -> Result<()> {
        for connector in self.connectors {
            let id = graph.declare("connector", &connector.name)?;
            if connector.name.contains('.') {
                return Err("connector names cannot contain a dot".into());
            }
            if let Some(part) = connector.part {
                graph.edge(&key("part", &part)?, &id, "wiring.connectors.part")?;
            }
        }
        for wire in self.wires {
            let id = graph.declare("wire", &wire.name)?;
            for end in [wire.from, wire.to] {
                let (name, _) = end
                    .split_once('.')
                    .filter(|(_, pin)| !pin.is_empty() && !pin.contains('.'))
                    .ok_or("wire endpoint must be connector.pin")?;
                graph.edge(&key("connector", name)?, &id, &end)?;
            }
        }
        for tie in self.ties {
            let id = graph.declare("tie", &tie.name)?;
            for wire in tie.wires {
                graph.edge(&key("wire", &wire)?, &id, "wiring.ties.wires")?;
            }
        }
        Ok(())
    }
}
