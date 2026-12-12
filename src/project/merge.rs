mod order;
#[cfg(test)]
mod tests;

use super::{diff::index, validate, Snapshot};
use crate::{history::Store, semantic};
use std::collections::{BTreeMap, BTreeSet};

fn reconcile<'a, T: PartialEq>(
    id: &str,
    base: &'a T,
    ours: &'a T,
    theirs: &'a T,
) -> Result<&'a T, String> {
    if ours == theirs || base == theirs {
        Ok(ours)
    } else if base == ours {
        Ok(theirs)
    } else {
        Err(format!("merge conflict on {id:?}, no revision written"))
    }
}

fn groups(
    base: &Snapshot,
    ours: &Snapshot,
    theirs: &Snapshot,
    out: &mut Snapshot,
) -> Result<(), String> {
    let keep: BTreeSet<_> = out.scene.parts.iter().map(|p| p.name.as_str()).collect();
    let keys: BTreeSet<_> = base
        .groups
        .keys()
        .chain(ours.groups.keys())
        .chain(theirs.groups.keys())
        .collect();
    let mut result = BTreeMap::new();
    for id in keys {
        // Removing a part automatically prunes its old memberships. Compare
        // each definition after applying that same pruning to all three tips.
        // Keep newly added references, so a concurrent deletion still fails.
        let old: BTreeSet<_> = base
            .groups
            .get(id)
            .into_iter()
            .flat_map(|g| &g.members)
            .collect();
        let normalized = |s: &Snapshot| {
            let mut group = s.groups.get(id).cloned();
            if let Some(g) = &mut group {
                g.members
                    .retain(|n| keep.contains(n.as_str()) || !old.contains(n));
            }
            group
        };
        if let Some(group) = reconcile(
            &format!("@{id}"),
            &normalized(base),
            &normalized(ours),
            &normalized(theirs),
        )? {
            result.insert(id.clone(), group.clone());
        }
    }
    out.groups = result;
    out.scene.name = reconcile(
        "scene title",
        &base.scene.name,
        &ours.scene.name,
        &theirs.scene.name,
    )?
    .clone();
    Ok(())
}

fn check_locks(before: &Snapshot, after: &Snapshot) -> Result<(), String> {
    let old = index(before);
    let next = index(after);
    for (id, g) in &before.groups {
        if g.locked {
            for name in semantic::select(before, &format!("@{id}"))? {
                if old.get(name.as_str()) != next.get(name.as_str()) {
                    return Err(format!(
                        "cannot merge changes to locked part {name:?} in @{id}"
                    ));
                }
            }
        }
    }
    Ok(())
}

// Treat each part as an indivisible unit. Selective imports keep target
// ordering and append additions in source order. Full merges reconcile order.
fn combine(
    base: &Snapshot,
    ours: &Snapshot,
    theirs: &Snapshot,
    selector: Option<&str>,
) -> Result<Snapshot, String> {
    let mut out = ours.clone();
    let a = index(base);
    let b = index(ours);
    let c = index(theirs);
    let filter = if let Some(q) = selector {
        let mut names = semantic::select(theirs, q).or_else(|_| {
            let deleted = semantic::select(base, q)?;
            if deleted.iter().any(|n| c.contains_key(n.as_str())) {
                return Err(format!("selector {q:?} no longer exists on source"));
            }
            Ok::<_, String>(deleted)
        })?;
        // A historical member counts as deleted only when that part is
        // actually absent, not when reassigned to a different assembly.
        if let Ok(prior) = semantic::select(base, q) {
            names.extend(prior.into_iter().filter(|n| !c.contains_key(n.as_str())));
        }
        Some(names)
    } else {
        None
    };
    let mut seen = BTreeSet::new();
    out.scene.parts.clear();
    for p in ours
        .scene
        .parts
        .iter()
        .chain(&theirs.scene.parts)
        .chain(&base.scene.parts)
    {
        let n = p.name.as_str();
        if !seen.insert(n) {
            continue;
        }
        let choice = if filter.as_ref().is_some_and(|s| !s.contains(n)) {
            b.get(n)
        } else {
            *reconcile(n, &a.get(n), &b.get(n), &c.get(n))?
        };
        if let Some(part) = choice {
            out.scene.parts.push((**part).clone());
        }
    }
    if selector.is_some() {
        let keep = index(&out)
            .keys()
            .map(|n| n.to_string())
            .collect::<BTreeSet<_>>();
        for g in out.groups.values_mut() {
            g.members.retain(|n| keep.contains(n));
        }
    } else {
        order::merge(base, ours, theirs, &mut out.scene.parts)?;
        groups(base, ours, theirs, &mut out)?;
    }
    check_locks(ours, &out)?;
    if selector.is_none() {
        check_locks(theirs, &out)?;
    }
    validate(&out)?;
    Ok(out)
}

/// Only a whole-model merge incorporates the second parent's history.
pub fn merge(
    store: &Store,
    target: &str,
    source: &str,
    selector: Option<&str>,
) -> Result<u64, String> {
    let ours = store.resolve(target)?;
    let theirs = store.resolve(source)?;
    let common = store.base(ours, theirs)?;
    if common == theirs {
        return Err("already merged".into());
    }
    let current = store.read(ours)?;
    let next = combine(
        &store.read(common)?,
        &current,
        &store.read(theirs)?,
        selector,
    )?;
    if next == current && selector.is_some() {
        return Err("selected parts have no incoming changes".into());
    }
    let label = selector.map(|s| format!(" ({s})")).unwrap_or_default();
    let message = format!("Merge revision {theirs}{label}");
    store.commit(
        target,
        ours,
        &next,
        &message,
        selector.is_none().then_some(theirs),
    )
}
