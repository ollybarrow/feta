//! Local undo is scoped to one protocol connection. Persistent model history
//! has its own branch IDs and is never rewound by a session edit.
mod transaction;
use super::{assist, tool, Fault, Session};
use serde_json::{json, Map, Value};
use std::collections::VecDeque;

const MAX_HISTORY: usize = 32;
const MAX_BYTES: usize = 32 << 20;

#[derive(Default)]
pub(crate) struct Journal {
    revision: u64,
    past: VecDeque<Vec<u8>>,
    future: VecDeque<Vec<u8>>,
}

fn remember(stack: &mut VecDeque<Vec<u8>>, bytes: Vec<u8>) {
    stack.push_back(bytes);
    while stack.len() > MAX_HISTORY || stack.iter().map(Vec::len).sum::<usize>() > MAX_BYTES {
        stack.pop_front();
    }
}

pub(super) fn record(
    s: &mut Session,
    operation: impl FnOnce(&mut Session) -> Result<Value, Fault>,
) -> Result<Value, Fault> {
    let before = serde_json::to_vec(&s.scene())?;
    let mut journal = std::mem::take(&mut s.journal);
    // A host may also change Session directly between protocol calls.
    if journal.revision != s.revision {
        journal = Journal::default();
    }
    let revision = s.revision;
    let result = operation(s);
    if result.is_ok() && s.revision != revision {
        remember(&mut journal.past, before);
        journal.future.clear();
        journal.revision = s.revision;
    }
    s.journal = journal;
    result
}

fn restore(s: &mut Session, undo: bool) -> Result<Value, Fault> {
    let stack = if undo {
        &s.journal.past
    } else {
        &s.journal.future
    };
    let bytes = stack
        .back()
        .filter(|_| s.journal.revision == s.revision)
        .ok_or(if undo {
            "no earlier session revision available"
        } else {
            "no edit to redo"
        })?;
    let mut next = Session::default();
    next.load(serde_json::from_slice(bytes)?)?;
    let current = serde_json::to_vec(&s.scene())?;
    let mut journal = std::mem::take(&mut s.journal);
    if undo {
        journal.past.pop_back();
        remember(&mut journal.future, current);
    } else {
        journal.future.pop_back();
        remember(&mut journal.past, current);
    }
    next.revision = s.revision + 1;
    journal.revision = next.revision;
    next.journal = journal;
    *s = next;
    let mut result = s.summary();
    result["canUndo"] = json!(!s.journal.past.is_empty());
    result["canRedo"] = json!(!s.journal.future.is_empty());
    Ok(result)
}

pub(super) fn descriptors() -> Vec<Value> {
    vec![
        tool("transaction","Stage up to 64 edits including expanded model_recipe steps. A fitted recipe must be the sole step. Commit one undoable revision only if all checks and executable intents pass (16 total including recipe checks). Use dryRun to test without committing. Preview adds an image and still allows a commit. Inspect pass and committed.",
            json!({"steps":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","additionalProperties":false,"required":["op","args"],"properties":{
                "op":{"type":"string","enum":["load","put","edit","remove","model_recipe"]},
                "args":{"type":"object","description":"Arguments of the corresponding tool. Set ifRevision on the transaction."}
            }}},"preview":{"type":"boolean","default":false},
            "dryRun":{"type":"boolean","default":false,"description":"Return candidate measurements without changing the live session or undo history."},
            "checks":assist::checks::schema(), "intents":assist::intent::schema(),
            "impact":assist::impact_options()}),&["steps"]),
        tool("undo","Restore the previous scene as a new revision. Session only, up to 32 recent changes within 32 MiB.",json!({}),&[]),
        tool("redo","Reapply a scene edit after undo. Making a new edit discards redo.",json!({}),&[]),
    ]
}

pub(super) fn run(s: &mut Session, op: &str, fields: Map<String, Value>) -> Result<Value, Fault> {
    if op != "transaction" {
        return restore(s, op == "undo");
    }
    transaction::stage(s, fields)
}
