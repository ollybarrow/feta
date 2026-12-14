//! Atomic edits on named parts and semantic assemblies. Geometry validation
//! and packed export are handled by the project before it advances a branch.
mod graph;
#[cfg(test)]
mod tests;
mod transform;

use crate::{
    model::{parse_color, valid_name, Part},
    project::{Group, Snapshot},
};
pub use graph::{select, validate};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;
pub(crate) use transform::Transform;

fn unit_scale() -> f64 {
    1.
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Op {
    Group {
        id: String,
        role: String,
        #[serde(default)]
        members: Vec<String>,
        parent: Option<String>,
        #[serde(default)]
        locked: bool,
    },
    Ungroup {
        id: String,
    },
    Transform {
        select: String,
        #[serde(default)]
        offset: [f64; 3],
        #[serde(default)]
        pivot: [f64; 3],
        #[serde(default = "unit_scale")]
        scale: f64,
    },
    Paint {
        select: String,
        color: String,
    },
    Remove {
        select: String,
    },
    Put {
        part: Box<Part>,
    },
    Rename {
        name: String,
    },
}

fn editable(
    s: &Snapshot,
    selector: &str,
    locked: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let names = select(s, selector)?;
    if names.is_empty() {
        return Err(format!("selector {selector:?} has no members"));
    }
    if let Some(part) = names.intersection(locked).next() {
        return Err(format!("part {part:?} is locked"));
    }
    Ok(names)
}

fn execute(s: &mut Snapshot, op: Op, locked: &mut BTreeSet<String>) -> Result<(), String> {
    match op {
        Op::Group {
            id,
            role,
            members,
            parent,
            locked: protect,
        } => {
            let mut parts = BTreeSet::new();
            for selector in members {
                parts.extend(select(s, &selector)?);
            }
            let group = Group {
                role,
                members: parts.into_iter().collect(),
                parent,
                locked: protect,
            };
            s.groups.insert(id, group);
            validate(s)?;
            locked.extend(graph::protected(s));
        }
        Op::Ungroup { id } => {
            s.groups
                .remove(&id)
                .ok_or_else(|| format!("unknown group {id:?}"))?;
            validate(s)?;
        }
        Op::Transform {
            select,
            offset,
            pivot,
            scale,
        } => {
            if !scale.is_finite() || scale <= 0. {
                return Err("scale must be positive and finite".into());
            }
            let transform = Transform {
                offset,
                pivot,
                scale,
            };
            let names = editable(s, &select, locked)?;
            for part in &mut s.scene.parts {
                if names.contains(&part.name) {
                    transform.apply(&mut part.shape);
                }
            }
        }
        Op::Paint { select, color } => {
            parse_color(Some(&color))?;
            let names = editable(s, &select, locked)?;
            for part in &mut s.scene.parts {
                if names.contains(&part.name) {
                    part.color = Some(color.clone());
                }
            }
        }
        Op::Remove { select } => {
            let names = editable(s, &select, locked)?;
            s.scene.parts.retain(|p| !names.contains(&p.name));
            for group in s.groups.values_mut() {
                group.members.retain(|m| !names.contains(m));
            }
        }
        Op::Put { part } => {
            if locked.contains(&part.name) {
                return Err(format!("part {:?} is locked", part.name));
            }
            match s.scene.parts.iter_mut().find(|p| p.name == part.name) {
                Some(current) => *current = *part,
                None => s.scene.parts.push(*part),
            }
        }
        Op::Rename { name } => {
            if !valid_name(&name) {
                return Err("invalid scene name".into());
            }
            s.scene.name = name;
        }
    }
    Ok(())
}

/// Resolve selectors in order on a private copy. A lock protects members for
/// the rest of the batch, even if their group is removed or redefined.
pub fn apply(base: &Snapshot, ops: &[Value]) -> Result<Snapshot, String> {
    apply_with_locks(base, ops).map(|(next, _)| next)
}

/// Keep every lock encountered during the batch for dependent geometry updates.
pub(crate) fn apply_with_locks(
    base: &Snapshot,
    ops: &[Value],
) -> Result<(Snapshot, BTreeSet<String>), String> {
    validate(base)?;
    let mut next = base.clone();
    let mut locked = graph::protected(base);
    for (i, raw) in ops.iter().enumerate() {
        serde_json::from_value(raw.clone())
            .map_err(|e| e.to_string())
            .and_then(|op| execute(&mut next, op, &mut locked))
            .map_err(|error| format!("operation {}: {error}", i + 1))?;
    }
    Ok((next, locked))
}
