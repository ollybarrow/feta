//! Local undo is scoped to one protocol connection. Persistent model history
//! has its own branch IDs and is never rewound by a session edit.
use super::{required, tool, Fault, Session};
use serde::Deserialize;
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
    let result = operation(s);
    if result.is_ok() {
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    op: String,
    args: Value,
}

pub(super) fn descriptors() -> Vec<Value> {
    vec![
        tool("transaction","Commit up to 64 load, put, edit or remove steps as one undoable scene revision. A failed step leaves the scene unchanged. Set preview to request a PNG.",
            json!({"steps":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","additionalProperties":false,"required":["op","args"],"properties":{
                "op":{"type":"string","enum":["load","put","edit","remove"]},
                "args":{"type":"object","description":"Arguments of the corresponding tool. Set ifRevision on the transaction."}
            }}},"preview":{"type":"boolean","default":false}}),&["steps"]),
        tool("undo","Restore the previous scene as a new revision. Session only, up to 32 recent changes within 32 MiB.",json!({}),&[]),
        tool("redo","Reapply a scene edit after undo. Making a new edit discards redo.",json!({}),&[]),
    ]
}

pub(super) fn run(
    s: &mut Session,
    op: &str,
    mut fields: Map<String, Value>,
) -> Result<Value, Fault> {
    if op != "transaction" {
        return restore(s, op == "undo");
    }
    let steps: Vec<Step> = required(&mut fields, "steps")?;
    if !(1..=64).contains(&steps.len()) {
        return Err("expected 1 to 64 transaction steps".into());
    }
    let preview: bool = fields
        .remove("preview")
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or(false);
    let mut next = Session::default();
    next.load(s.scene())?;
    let count = steps.len();
    for (index, step) in steps.into_iter().enumerate() {
        // Only in-memory changes can be rolled back. No file, worker, network,
        // undo stack or nested transaction operations are accepted here.
        let apply = || -> Result<(), Fault> {
            if !matches!(step.op.as_str(), "load" | "put" | "edit" | "remove") {
                return Err("transaction accepts only load, put, edit and remove".into());
            }
            if step.args.get("ifRevision").is_some() {
                return Err("supply ifRevision on the transaction".into());
            }
            let fields = super::validate(&next, &step.op, step.args)?;
            super::dispatch(&mut next, &step.op, fields)?;
            Ok(())
        };
        if let Err(mut e) = apply() {
            e.message = format!("steps[{index}] {}: {}", step.op, e.message);
            e.report = Some(json!({"index":index,"op":step.op,"applied":0,"revision":s.revision}));
            return Err(e);
        }
    }
    next.revision = s.revision + 1;
    let mut result = next.summary();
    result["applied"] = json!(count);
    if preview {
        let mut pic = super::render::run(&next, Map::new())?;
        result["pngBase64"] = pic["pngBase64"].take();
    }
    *s = next;
    Ok(result)
}
