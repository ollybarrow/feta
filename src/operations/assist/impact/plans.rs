//! Extract only fields with reference semantics. Plan solvers, not this
//! dependency scan, validate the geometry and numerical specifications.
use super::{key, Deserialize, Graph, Result};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Relation {
    reference: String,
    target: String,
}

#[derive(Deserialize)]
pub(super) struct Assembly {
    #[serde(default)]
    groups: BTreeMap<String, Vec<String>>,
    mates: Vec<Relation>,
}

impl Assembly {
    pub(super) fn register(self, graph: &mut Graph) -> Result<()> {
        let mut owners = BTreeMap::new();
        for (name, parts) in &self.groups {
            let group = graph.declare("group", name)?;
            if parts.is_empty() || graph.has_part(name) {
                return Err(format!("empty or ambiguous {group}").into());
            }
            for member in parts {
                if self.groups.contains_key(member) || owners.insert(member, name).is_some() {
                    return Err(format!("ambiguous group member {member:?}").into());
                }
                graph.edge(&key("part", member)?, &group, "assembly.groups")?;
            }
        }
        let owner = |name: &String| {
            if let Some(group) = owners.get(name) {
                key("group", group)
            } else if self.groups.contains_key(name) {
                key("group", name)
            } else {
                key("part", name)
            }
        };
        for (i, mate) in self.mates.iter().enumerate() {
            let source = owner(&mate.reference)?;
            let target = owner(&mate.target)?;
            let via = format!("assembly.mates[{i}]");
            let check = format!("mate:{i}");
            graph.edge(&source, &check, &via)?;
            graph.edge(&target, &check, &via)?;
            if let Some(group) = target.strip_prefix("group:") {
                for member in &self.groups[group] {
                    graph.edge(&source, &key("part", member)?, &via)?;
                }
            } else {
                graph.edge(&source, &target, &via)?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(super) struct Parametric {
    #[serde(default)]
    constraints: Vec<Relation>,
    #[serde(default)]
    dimensions: Vec<Part>,
}

#[derive(Deserialize)]
struct Part {
    part: String,
}

impl Parametric {
    pub(super) fn register(self, graph: &mut Graph) -> Result<()> {
        for (i, binding) in self.dimensions.iter().enumerate() {
            graph.edge(
                &key("part", &binding.part)?,
                &format!("binding:{i}"),
                "parametric.dimensions",
            )?;
        }
        for (i, constraint) in self.constraints.iter().enumerate() {
            let via = format!("parametric.constraints[{i}]");
            let source = key("part", &constraint.reference)?;
            let target = key("part", &constraint.target)?;
            let check = format!("constraint:{i}");
            graph.edge(&source, &target, &via)?;
            graph.edge(&target, &check, &via)?;
            graph.edge(&source, &check, &via)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(super) struct Tolerance {
    dimensions: BTreeMap<String, Dimension>,
    #[serde(default)]
    fits: Vec<Fit>,
    #[serde(default)]
    stacks: Vec<Stack>,
    #[serde(default)]
    adjustments: Vec<Part>,
}

#[derive(Deserialize)]
struct Dimension {
    part: Option<String>,
}

#[derive(Deserialize)]
struct Fit {
    name: String,
    hole: String,
    shaft: Option<String>,
}

#[derive(Deserialize)]
struct Stack {
    name: String,
    add: Vec<String>,
    #[serde(default)]
    subtract: Vec<String>,
}

impl Tolerance {
    pub(super) fn register(self, graph: &mut Graph) -> Result<()> {
        for (i, item) in self.adjustments.iter().enumerate() {
            graph.edge(
                &key("part", &item.part)?,
                &format!("adjustment:{i}"),
                "tolerance.adjustments",
            )?;
        }
        for (name, dim) in self.dimensions {
            let dest = graph.declare("dimension", &name)?;
            if let Some(part) = dim.part {
                graph.edge(&key("part", &part)?, &dest, "tolerance.dimensions")?;
            }
        }
        for fit in self.fits {
            let item = graph.declare("fit", &fit.name)?;
            graph.edge(&key("dimension", &fit.hole)?, &item, "tolerance.fits.hole")?;
            if let Some(shaft) = fit.shaft {
                graph.edge(&key("dimension", &shaft)?, &item, "tolerance.fits.shaft")?;
            }
        }
        for stack in self.stacks {
            let item = graph.declare("stack", &stack.name)?;
            for dim in stack.add.into_iter().chain(stack.subtract) {
                graph.edge(&key("dimension", &dim)?, &item, "tolerance.stacks")?;
            }
        }
        Ok(())
    }
}
