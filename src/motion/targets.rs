//! Imported meshes and editable scenes share one solver and measurement pipeline.
use crate::{collision::Collider, inspect, model::Mesh, project::Snapshot, semantic};
use std::collections::{BTreeMap, BTreeSet};

pub(super) enum Targets<'a> {
    Native(&'a Snapshot),
    Imported(BTreeMap<&'a str, &'a Mesh>),
}
impl Targets<'_> {
    pub fn has(&self, name: &str) -> bool {
        match self {
            Self::Native(s) => s.scene.parts.iter().any(|p| p.name == name),
            Self::Imported(items) => items.contains_key(name),
        }
    }
    pub fn select(&self, selector: &str) -> Result<BTreeSet<String>, String> {
        match self {
            Self::Native(s) => semantic::select(s, selector),
            Self::Imported(items) => {
                if let Some(prefix) = selector
                    .strip_suffix('*')
                    .filter(|_| !selector.starts_with("part:"))
                {
                    return Ok(items
                        .keys()
                        .filter(|k| k.starts_with(prefix))
                        .map(|k| k.to_string())
                        .collect());
                }
                let name = selector.strip_prefix("part:").unwrap_or(selector);
                if !self.has(name) {
                    return Err(format!("unknown imported node {name:?}"));
                }
                Ok(BTreeSet::from([name.to_owned()]))
            }
        }
    }
    pub fn colliders(
        &self,
        bytes: &[u8],
        names: &BTreeSet<String>,
    ) -> Result<BTreeMap<String, Collider>, String> {
        match self {
            Self::Native(_) => inspect::colliders(bytes, names),
            Self::Imported(map) => Ok(names
                .iter()
                .map(|name| (name.clone(), Collider::new(map[name.as_str()])))
                .collect()),
        }
    }
}
