//! Selections name specific parts. A lost member invalidates the entire
//! selection, even if a later step restores a part under the same name.
use super::{Fault, Step, Value};
use crate::model::valid_name;
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Groups {
    active: BTreeMap<String, Vec<String>>,
    retired: BTreeSet<String>,
}

impl Groups {
    pub(super) fn expand(&self, step: &mut Step) -> Result<(), Fault> {
        if let Some(id) = &step.save_as {
            if !valid_name(id) {
                return Err("invalid saveAs selection name".into());
            }
            if self.active.contains_key(id) || self.retired.contains(id) {
                return Err(format!("duplicate saveAs selection {id:?}").into());
            }
        }
        if let Some(mode) = &step.capture {
            if step.save_as.is_none() || !matches!(mode.as_str(), "added" | "result") {
                return Err("capture requires saveAs and must be added or result".into());
            }
        }
        if let Some(id) = &step.use_group {
            let fields = step.args.as_object_mut().ok_or("args must be an object")?;
            if fields.contains_key("parts") {
                return Err("use cannot be combined with args.parts".into());
            }
            if self.retired.contains(id) {
                return Err(
                    format!("selection {id:?} is stale after a removal, rename or join").into(),
                );
            }
            let names = self
                .active
                .get(id)
                .ok_or_else(|| format!("unknown selection {id:?}"))?;
            fields.insert("parts".into(), json!(names));
        }
        Ok(())
    }

    pub(super) fn record(
        &mut self,
        step: &Step,
        before: &[String],
        after: &[String],
    ) -> Result<Value, Fault> {
        let old: BTreeSet<_> = before.iter().map(String::as_str).collect();
        let new: BTreeSet<_> = after.iter().map(String::as_str).collect();
        let added: Vec<_> = after.iter().filter(|n| !old.contains(n.as_str())).collect();
        let removed: Vec<_> = before
            .iter()
            .filter(|n| !new.contains(n.as_str()))
            .collect();
        let selected = step
            .args
            .get("parts")
            .map(Vec::<&str>::deserialize)
            .transpose()?;

        // Set differences alone miss simultaneous swaps and joins which
        // take the name of a consumed input.
        let changed = |name: &String| {
            let key = name.as_str();
            !new.contains(key)
                || match step.op.as_str() {
                    "scene_rename" => step.args["names"].get(key).is_some_and(|to| to != key),
                    "scene_join" => selected.as_ref().is_none_or(|names| names.contains(&key)),
                    _ => false,
                }
        };
        self.active.retain(|id, names| {
            if names.iter().any(changed) {
                self.retired.insert(id.clone());
                false
            } else {
                true
            }
        });

        let mut report = json!({"added":added,"removed":removed});
        if let Some(id) = &step.save_as {
            let names = if step.capture.as_deref() == Some("added") {
                added.into_iter().cloned().collect()
            } else if super::generators::find(&step.op).is_some() {
                vec![String::deserialize(&step.args["name"])?]
            } else if let Some(selected) = selected {
                selected
                    .into_iter()
                    .filter(|name| new.contains(name))
                    .map(str::to_owned)
                    .chain(added.into_iter().cloned())
                    .collect()
            } else {
                after.to_vec()
            };
            if names.is_empty() {
                return Err(format!("cannot save empty selection {id:?}").into());
            }
            self.active.insert(id.clone(), names);
            report["saveAs"] = json!(id);
        }
        Ok(report)
    }

    pub(super) fn selections(&self) -> Value {
        json!(self.active)
    }
}
