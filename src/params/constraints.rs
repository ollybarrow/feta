//! Directed relationships between the world-space bounds of named parts.
mod geometry;
use crate::{
    model::{self, Mesh, Part, Shape},
    project::{self, Snapshot},
    semantic::Transform,
};
use geometry::{adjust, Bounds};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Anchor {
    Min,
    #[default]
    Center,
    Max,
}

#[derive(Deserialize)]
struct Constraint<'a> {
    target: &'a str,
    reference: &'a str,
    axis: Axis,
    #[serde(default)]
    offset: f64,
    #[serde(flatten)]
    relation: Relation,
}

fn one() -> f64 {
    1.
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Relation {
    Align {
        #[serde(default)]
        anchor: Anchor,
        reference_anchor: Option<Anchor>,
    },
    MatchSize {
        reference_axis: Option<Axis>,
        #[serde(default = "one")]
        factor: f64,
        #[serde(default)]
        uniform: bool,
    },
}

impl Constraint<'_> {
    fn conflicts(&self, other: &Self) -> bool {
        match (self.relation, other.relation) {
            (Relation::Align { .. }, Relation::Align { .. }) => self.axis == other.axis,
            (Relation::MatchSize { uniform: a, .. }, Relation::MatchSize { uniform: b, .. }) => {
                a || b || self.axis == other.axis
            }
            _ => false,
        }
    }

    fn goal(&self, reference: Bounds) -> f64 {
        let value = match self.relation {
            Relation::Align {
                anchor,
                reference_anchor,
            } => reference.point(self.axis, reference_anchor.unwrap_or(anchor)),
            Relation::MatchSize {
                reference_axis,
                factor,
                ..
            } => reference.size(reference_axis.unwrap_or(self.axis)) * factor,
        };
        value + self.offset
    }
}

pub(super) fn solve(
    model: &mut Snapshot,
    locked: &BTreeSet<String>,
    items: &[Value],
) -> Result<(), String> {
    // Validate edited geometry and the aggregate mesh budget before traversing it.
    let mut bounds: BTreeMap<_, _> = project::session(model)?
        .meshes()
        .into_iter()
        .zip(&model.scene.parts)
        .map(|(m, p)| (p.name.clone(), Bounds::measure(m).design(p)))
        .collect();
    let mut pending = BTreeMap::<_, Vec<Constraint>>::new();
    for (i, item) in items.iter().enumerate() {
        if item
            .as_object()
            .is_none_or(|fields| fields.values().any(Value::is_null))
        {
            return Err(format!(
                "constraint {} must be an object without null fields",
                i + 1
            ));
        }
        let c = Constraint::deserialize(item).map_err(|e| format!("constraint {}: {e}", i + 1))?;
        for name in [c.target, c.reference] {
            if !bounds.contains_key(name) {
                return Err(format!("constraint {}: unknown part {name:?}", i + 1));
            }
        }
        if locked.contains(c.target) {
            return Err(format!(
                "constraint {}: part {:?} is locked",
                i + 1,
                c.target
            ));
        }
        let rules = pending.entry(c.target).or_default();
        if rules.iter().any(|prior| c.conflicts(prior)) {
            return Err(format!(
                "constraint {} conflicts with another constraint on {:?}",
                i + 1,
                c.target
            ));
        }
        rules.push(c);
    }

    // A reference is ready only after all its own size and position rules.
    while !pending.is_empty() {
        let name = pending
            .iter()
            .find(|(_, rules)| rules.iter().all(|c| !pending.contains_key(c.reference)))
            .map(|(&name, _)| name)
            .ok_or_else(|| format!("constraint cycle among {:?}", pending.keys()))?;
        let rules = pending.remove(name).unwrap();
        let part = model
            .scene
            .parts
            .iter_mut()
            .find(|p| p.name == name)
            .unwrap();
        let measured =
            adjust(part, &rules, &bounds).map_err(|e| format!("constraints on {name:?}: {e}"))?;
        *bounds.get_mut(name).unwrap() = measured;
    }
    Ok(())
}
