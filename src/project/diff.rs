use super::Snapshot;
use crate::model::Part;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) fn index(snapshot: &Snapshot) -> BTreeMap<&str, &Part> {
    snapshot
        .scene
        .parts
        .iter()
        .map(|p| (p.name.as_str(), p))
        .collect()
}

fn compare<K: Ord + serde::Serialize, T: PartialEq>(
    a: &BTreeMap<K, T>,
    b: &BTreeMap<K, T>,
) -> Value {
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut unchanged = 0;
    for (name, current) in b {
        match a.get(name) {
            None => added.push(name),
            Some(old) if old != current => changed.push(name),
            _ => unchanged += 1,
        }
    }
    let removed = a.keys().filter(|n| !b.contains_key(n)).collect::<Vec<_>>();
    json!({"added":added, "removed":removed, "changed":changed, "unchanged":unchanged})
}

/// Compare authored data, independent of triangle ordering or quantization.
pub fn diff(before: &Snapshot, after: &Snapshot) -> Value {
    let a = index(before);
    let b = index(after);
    let mut summary = compare(&a, &b);
    let mut geometry = Vec::new();
    let mut appearance = Vec::new();
    for (name, now) in b {
        if let Some(old) = a.get(name) {
            if old.shape != now.shape {
                geometry.push(name);
            }
            if old.color != now.color || old.material != now.material {
                appearance.push(name);
            }
        }
    }
    summary["geometry"] = json!(geometry);
    summary["appearance"] = json!(appearance);
    summary["groups"] = compare(&before.groups, &after.groups);
    summary["name"] = json!([before.scene.name, after.scene.name]);
    let common = |x: &Snapshot, y: &Snapshot| {
        let other = index(y);
        x.scene
            .parts
            .iter()
            .filter(|p| other.contains_key(p.name.as_str()))
            .map(|p| p.name.clone())
            .collect::<Vec<_>>()
    };
    summary["reordered"] = json!(common(before, after) != common(after, before));
    summary
}
