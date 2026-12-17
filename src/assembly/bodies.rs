//! Index the scene by rigid body and check constraints before moving anything.
use super::Mate;
use crate::model::{self, Scene};
use std::collections::BTreeMap;

pub(super) struct Bodies {
    pub(super) members: BTreeMap<String, Vec<String>>,
    pub(super) owner: BTreeMap<String, String>,
    pub(super) indices: BTreeMap<String, usize>,
}

impl Bodies {
    pub(super) fn new(
        scene: &Scene,
        groups: BTreeMap<String, Vec<String>>,
    ) -> Result<Self, String> {
        let indices: BTreeMap<_, _> = scene
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.clone(), i))
            .collect();
        let mut owner = BTreeMap::new();
        let mut members = groups;
        for (group, parts) in &members {
            if !model::valid_name(group) || parts.is_empty() || indices.contains_key(group) {
                return Err(format!("invalid, empty or ambiguous group {group:?}"));
            }
            owner.insert(group.clone(), group.clone());
            for p in parts {
                if !indices.contains_key(p) {
                    return Err(format!("group {group:?} references unknown part {p:?}"));
                }
                if owner.insert(p.clone(), group.clone()).is_some() {
                    return Err(format!("part {p:?} cannot appear twice in rigid groups"));
                }
            }
        }
        for p in indices.keys() {
            if !owner.contains_key(p) {
                members.insert(p.clone(), vec![p.clone()]);
                owner.insert(p.clone(), p.clone());
            }
        }
        Ok(Self {
            members,
            owner,
            indices,
        })
    }

    pub(super) fn resolve(&self, name: &str) -> Result<&str, String> {
        self.owner
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("unknown assembly part or group {name:?}"))
    }

    pub(super) fn schedule(&self, mates: &[Mate]) -> Result<BTreeMap<&str, Vec<usize>>, String> {
        let mut pending = BTreeMap::<&str, Vec<usize>>::new();
        for (i, m) in mates.iter().enumerate() {
            let target = self.resolve(&m.target)?;
            if target == self.resolve(&m.reference)? {
                return Err(format!(
                    "mate {} references its own rigid body {target:?}",
                    i + 1
                ));
            }
            let rules = pending.entry(target).or_default();
            if rules
                .iter()
                .any(|&n| mates[n].axes().iter().zip(m.axes()).any(|(a, b)| *a && b))
            {
                return Err(format!("mate {} overconstrains {target:?}", i + 1));
            }
            rules.push(i);
        }
        Ok(pending)
    }
}
