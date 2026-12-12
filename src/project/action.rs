use super::{describe, diff, edit, merge, validate, Edit};
use crate::history::Store;
use serde::Deserialize;
use serde_json::{json, Value};

/// Commands that operate on persistent project revisions, independent of a
/// live modeling session. References use a branch name or a decimal string.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Branches {},
    Branch {
        branch: String,
        from: Option<String>,
    },
    Edit {
        branch: String,
        patch: Edit,
    },
    Show {
        at: String,
        select: Option<String>,
    },
    Diff {
        from: String,
        to: String,
    },
    Log {
        at: String,
    },
    Merge {
        branch: String,
        from: String,
        select: Option<String>,
    },
    Restore {
        branch: String,
        from: String,
    },
}

fn update(branch: &str, id: u64) -> Value {
    json!({"branch":branch,"revision":id})
}

impl Action {
    pub fn run(self, store: &Store) -> Result<Value, String> {
        match self {
            Self::Branches {} => Ok(json!(store.branches()?)),
            Self::Branch { branch, from } => {
                let id = store.resolve(from.as_deref().unwrap_or("main"))?;
                store.branch(&branch, id)?;
                Ok(update(&branch, id))
            }
            Self::Log { at } => store.log(store.resolve(&at)?),
            Self::Edit { branch, patch } => Ok(update(&branch, edit(store, &branch, patch)?)),
            Self::Show { at, select } => {
                let id = store.resolve(&at)?;
                describe(&store.read(id)?, id, select.as_deref())
            }
            Self::Diff { from, to } => {
                let (left, right) = (store.resolve(&from)?, store.resolve(&to)?);
                let mut result = diff(&store.read(left)?, &store.read(right)?);
                result["from"] = json!(left);
                result["to"] = json!(right);
                Ok(result)
            }
            Self::Merge {
                branch,
                from,
                select,
            } => Ok(update(
                &branch,
                merge(store, &branch, &from, select.as_deref())?,
            )),
            Self::Restore { branch, from } => {
                let head = store.resolve(&branch)?;
                let id = store.resolve(&from)?;
                let prior = store.read(id)?;
                validate(&prior)?;
                let message = format!("Restore revision {id}");
                let revision = store.commit(&branch, head, &prior, &message, None)?;
                Ok(update(&branch, revision))
            }
        }
    }
}
