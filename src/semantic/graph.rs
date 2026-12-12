use crate::{model::valid_name, project::Snapshot};
use std::collections::{BTreeMap, BTreeSet};

/// Check the explicit memberships and the acyclic assembly hierarchy.
pub fn validate(snapshot: &Snapshot) -> Result<(), String> {
    let names: BTreeSet<_> = snapshot.scene.parts.iter().map(|p| &p.name).collect();
    if names.len() != snapshot.scene.parts.len() {
        return Err("duplicate part name".into());
    }
    let mut checked = BTreeSet::new();
    for (id, group) in &snapshot.groups {
        if !valid_name(id) || !valid_name(&group.role) {
            return Err(format!("invalid group ID or role for {id:?}"));
        }
        let mut members = BTreeSet::new();
        for part in &group.members {
            if !names.contains(part) {
                return Err(format!("group {id:?} references missing part {part:?}"));
            }
            if !members.insert(part) {
                return Err(format!("duplicate member {part:?} in group {id:?}"));
            }
        }
        let mut chain = BTreeSet::new();
        let mut next = Some(id);
        while let Some(node) = next {
            if checked.contains(node) {
                break;
            }
            if !chain.insert(node) {
                return Err(format!("group cycle at {node:?}"));
            }
            let parent = snapshot
                .groups
                .get(node)
                .ok_or_else(|| format!("missing parent group {node:?}"))?;
            next = parent.parent.as_ref();
        }
        checked.extend(chain);
    }
    Ok(())
}

// Group links point upwards. Build the downward index once per query and traverse
// iteratively so a deeply nested assembly cannot exhaust the call stack.
fn expand<'a>(s: &'a Snapshot, mut roots: Vec<&'a str>) -> BTreeSet<String> {
    let mut children = BTreeMap::<&str, Vec<&str>>::new();
    for (id, group) in &s.groups {
        if let Some(parent) = &group.parent {
            children.entry(parent).or_default().push(id);
        }
    }
    let mut result = BTreeSet::new();
    let mut seen = BTreeSet::new();
    while let Some(id) = roots.pop() {
        if seen.insert(id) {
            result.extend(s.groups[id].members.iter().cloned());
            if let Some(ids) = children.get(id) {
                roots.extend(ids);
            }
        }
    }
    result
}

pub(super) fn protected(s: &Snapshot) -> BTreeSet<String> {
    let locked = s
        .groups
        .iter()
        .filter(|(_, g)| g.locked)
        .map(|(id, _)| id.as_str());
    expand(s, locked.collect())
}

/// Select by exact part name, prefix*, @assembly or role:ROLE. Prefix an
/// ambiguous literal part name with part:. A known empty group is inspectable.
pub fn select(s: &Snapshot, selector: &str) -> Result<BTreeSet<String>, String> {
    let missing = || format!("unknown or unmatched selector {selector:?}");
    if let Some(id) = selector.strip_prefix('@') {
        if !s.groups.contains_key(id) {
            return Err(missing());
        }
        return Ok(expand(s, vec![id]));
    }
    if let Some(role) = selector.strip_prefix("role:") {
        let groups: Vec<_> = s
            .groups
            .iter()
            .filter(|(_, g)| g.role == role)
            .map(|(id, _)| id.as_str())
            .collect();
        if groups.is_empty() {
            return Err(missing());
        }
        return Ok(expand(s, groups));
    }
    let names = s.scene.parts.iter().map(|p| &p.name);
    let matches: BTreeSet<_> = if let Some(name) = selector.strip_prefix("part:") {
        names.filter(|n| *n == name).cloned().collect()
    } else if let Some(prefix) = selector.strip_suffix('*') {
        names.filter(|n| n.starts_with(prefix)).cloned().collect()
    } else {
        names.filter(|n| *n == selector).cloned().collect()
    };
    if matches.is_empty() {
        Err(missing())
    } else {
        Ok(matches)
    }
}
