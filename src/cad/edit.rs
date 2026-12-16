//! Apply edits to the source before resolving any expressions. Each batch is
//! validated as a whole, so it may temporarily leave dangling references.
use super::history::Design;
use super::{read_json, Fault, HELP};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Insert {
        after: Option<String>,
        feature: Value,
    },
    Remove {
        id: String,
    },
    Replace {
        id: String,
        feature: Value,
    },
    Move {
        id: String,
        after: Option<String>,
    },
    Parameter {
        name: String,
        value: Value,
    },
    Outputs {
        ids: Vec<String>,
    },
}

fn index(features: &[Value], id: &str) -> Result<usize, String> {
    features
        .iter()
        .position(|f| f["id"] == id)
        .ok_or_else(|| format!("unknown feature {id:?}"))
}

fn insert(features: &mut Vec<Value>, after: Option<String>, feature: Value) -> Result<(), String> {
    let i = match after {
        Some(id) => index(features, &id)? + 1,
        None => 0,
    };
    let id = feature["id"].as_str().ok_or("feature requires an id")?;
    if features.iter().any(|f| f["id"] == id) {
        return Err(format!("duplicate feature {id:?}"));
    }
    features.insert(i, feature);
    Ok(())
}

impl Edit {
    fn apply(self, design: &mut Design) -> Result<(), String> {
        let features = &mut design.features;
        match self {
            Self::Insert { after, feature } => insert(features, after, feature)?,
            Self::Remove { id } => {
                features.remove(index(features, &id)?);
            }
            Self::Replace { id, feature } => {
                if feature["id"] != id {
                    return Err(format!("replacement must keep feature id {id:?}"));
                }
                let i = index(features, &id)?;
                features[i] = feature;
            }
            Self::Move { id, after } => {
                let feature = features.remove(index(features, &id)?);
                insert(features, after, feature)?;
            }
            Self::Parameter { name, value } => {
                design.parameters.insert(name, value);
            }
            Self::Outputs { ids } => design.outputs = Some(ids),
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Options {
    pub overrides: BTreeMap<String, f64>,
    pub tolerance: Option<f64>,
    toggles: BTreeMap<String, bool>,
    through: Option<String>,
    edits: Option<Batch>,
}

impl Options {
    fn toggle(&mut self, id: String, suppressed: bool) -> Result<(), Fault> {
        if self.toggles.insert(id.clone(), suppressed).is_some() {
            return Err(format!("duplicate suppression setting for {id:?}").into());
        }
        Ok(())
    }

    // Agent inputs are data, never command-line flags or paths to edit files.
    pub fn from_args(args: &Value, require_edit: bool) -> Result<Self, Fault> {
        let mut options = Self::default();
        if let Some(values) = args.get("overrides") {
            options.overrides = serde_json::from_value(values.clone())?;
        }
        if let Some(edits) = args.get("edits") {
            options.edits = Some(Batch {
                edits: serde_json::from_value(edits.clone())?,
            });
        }
        for key in ["suppress", "enable"] {
            if let Some(ids) = args.get(key) {
                for id in serde_json::from_value::<Vec<String>>(ids.clone())? {
                    options.toggle(id, key == "suppress")?;
                }
            }
        }
        if let Some(id) = args.get("through") {
            options.through = Some(serde_json::from_value(id.clone())?);
        }
        if require_edit
            && options.toggles.is_empty()
            && options.overrides.is_empty()
            && options.edits.is_none()
        {
            return Err("provide edits, overrides, suppress or enable".into());
        }
        Ok(options)
    }

    pub fn parse(flags: &[String], rebuild: bool) -> Result<Self, Fault> {
        let mut options = Self::default();
        if !flags.len().is_multiple_of(2) {
            return Err(HELP.into());
        }
        for [key, value] in flags.as_chunks::<2>().0 {
            match key.as_str() {
                "--set" => {
                    let (name, raw) = value.split_once('=').ok_or("expected --set NAME=NUMBER")?;
                    let number = raw
                        .parse::<f64>()
                        .map_err(|_| "expected --set NAME=NUMBER")?;
                    if options.overrides.insert(name.to_owned(), number).is_some() {
                        return Err(format!("duplicate override for parameter {name:?}").into());
                    }
                }
                "--suppress" | "--enable" => options.toggle(value.clone(), key == "--suppress")?,
                "--through" if options.through.is_none() => options.through = Some(value.clone()),
                "--edits" if options.edits.is_none() => {
                    let batch = read_json(value)?;
                    if !batch.is_object() {
                        return Err("expected a CAD edits object".into());
                    }
                    options.edits = Some(serde_json::from_value(batch)?);
                }
                "--tolerance-mm" if rebuild && options.tolerance.is_none() => {
                    let n = value.parse().map_err(|_| HELP)?;
                    super::check_tolerance(n)?;
                    options.tolerance = Some(n);
                }
                _ => return Err(HELP.into()),
            }
        }
        Ok(options)
    }

    pub fn apply(&mut self, design: &mut Design) -> Result<(), Fault> {
        if let Some(batch) = self.edits.take() {
            if !(1..=512).contains(&batch.edits.len()) {
                return Err("expected 1 to 512 CAD edits".into());
            }
            for (i, edit) in batch.edits.into_iter().enumerate() {
                edit.apply(design)
                    .map_err(|e| format!("edit {}: {e}", i + 1))?;
            }
        }
        for (id, suppressed) in &self.toggles {
            let i = index(&design.features, id)?;
            design.features[i]["suppressed"] = json!(suppressed);
        }
        if let Some(id) = &self.through {
            let end = index(&design.features, id)?;
            design.features.truncate(end + 1);
            design.outputs = Some(vec![id.clone()]);
        }
        Ok(())
    }
}
