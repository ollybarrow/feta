use super::{storage, Dimension, Fault, Project, Session, MAX_REVISIONS};
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Save {
    project: String,
    #[serde(default)]
    if_project_revision: u64,
    brief: Option<String>,
    decisions: Option<Vec<String>>,
    dimensions: Option<Vec<Dimension>>,
    tasks: Option<Vec<String>>,
    intents: Option<Vec<Value>>,
    workflow: Option<Map<String, Value>>,
    include_scene: Option<bool>,
}

pub(super) fn save(s: &Session, args: Value) -> Result<Value, Fault> {
    // Serde also accepts a positional array for a struct. Require named fields.
    if args["dimensions"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| !item.is_object()))
    {
        return Err("each dimension must be an object with name, value and unit".into());
    }
    let req: Save = serde_json::from_value(args)?;
    let current = storage::latest(&req.project)?;
    if current != req.if_project_revision {
        return Err(storage::conflict(current));
    }
    if current == MAX_REVISIONS {
        return Err("project revision limit reached. Choose a new project name".into());
    }
    let mut record = if current == 0 {
        Project {
            project: req.project,
            ..Project::default()
        }
    } else {
        storage::read(&req.project, current)?
    };
    record.project_revision += 1;
    if let Some(brief) = req.brief {
        record.brief = brief;
    }
    if let Some(decisions) = req.decisions {
        record.decisions = decisions;
    }
    if let Some(dimensions) = req.dimensions {
        record.dimensions = dimensions;
    }
    if let Some(tasks) = req.tasks {
        record.tasks = tasks;
    }
    if let Some(intents) = req.intents {
        record.intents = intents;
    }
    if let Some(workflow) = req.workflow {
        record.workflow = (!workflow.is_empty()).then_some(workflow);
    }
    if let Some(include) = req.include_scene {
        record.scene = include.then(|| s.scene());
        if record.scene.as_ref().is_some_and(|s| s.parts.is_empty()) {
            return Err("load a scene with parts before saving with includeScene".into());
        }
        record.source_revision = include.then_some(s.revision);
    }
    record.validate()?;
    storage::publish(&record)?;
    Ok(record.summary())
}
