use super::{Session, Stats};
use crate::model;
use serde_json::{Map, Value};

impl Session {
    pub fn edit(&mut self, name: &str, changes: Value) -> Result<Stats, String> {
        let i = *self
            .indices
            .get(name)
            .ok_or_else(|| format!("unknown part {name:?}"))?;
        let changes = changes
            .as_object()
            .filter(|c| !c.is_empty())
            .ok_or("changes must be a nonempty object")?;
        if changes.contains_key("name") {
            return Err("part names are stable; use put for a new name".into());
        }
        let entry = &mut self.entries[i];
        if let Some(color) = changes
            .get("color")
            .filter(|_| changes.len() == 1 && entry.source.material.is_none())
        {
            let color = if color.is_null() {
                None
            } else {
                Some(color.as_str().ok_or("color must be #RRGGBB")?)
            };
            entry.mesh.color = model::parse_color(color)?;
            entry.source.color = color.map(str::to_owned);
            self.revision += 1;
            return Ok(entry.stats.clone());
        }
        let mut source = serde_json::to_value(&entry.source).map_err(|e| e.to_string())?;
        merge(&mut source, changes)?;
        self.put(serde_json::from_value(source).map_err(|e| e.to_string())?)
    }
}

fn merge(target: &mut Value, patch: &Map<String, Value>) -> Result<(), String> {
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let object = target.as_object_mut().expect("object after initialization");
    for (key, value) in patch {
        if value.is_null() {
            object
                .remove(key)
                .ok_or_else(|| format!("unknown field {key:?} in deletion"))?;
        } else if let Some(child) = value.as_object() {
            merge(object.entry(key.clone()).or_insert(Value::Null), child)?;
        } else {
            object.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}
