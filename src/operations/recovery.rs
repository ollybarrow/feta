//! Recovery advice is inert data. Never retry an operation during error handling.
mod corrections;
mod schema;

use super::{catalog, protocol, Fault, Session};
use serde_json::{json, Value};

pub(super) use corrections::capture;

fn advice(kind: &str, guidance: &str, op: &str, args: Value) -> Value {
    json!({"kind":kind, "guidance":guidance, "nextCall":{"op":op, "args":args}})
}

fn read_scene(s: &Session, kind: &str, text: &str) -> Value {
    advice(
        kind,
        text,
        "scene_context",
        json!({"ifRevision":s.revision,"unit":"mm"}),
    )
}

fn schema_call(op: &str, kind: &str, text: &str) -> Value {
    advice(kind, text, "discover_tools", json!({"name":op}))
}

fn unknown(name: &str) -> Value {
    let names = protocol::catalogue()
        .iter()
        .filter_map(|row| row["name"].as_str());
    if let Some(candidate) = corrections::unique(name, names) {
        let mut res = schema_call(
            candidate,
            "unknown_operation",
            "Check the suggested operation and its arguments before calling it.",
        );
        res["suggestedOperation"] = json!(candidate);
        return res;
    }
    advice(
        "unknown_operation",
        "Choose a tool group or search by task with discover_tools.",
        "discover_tools",
        json!({"summary":true}),
    )
}

fn suggest(s: &Session, op: &str, context: &Value, err: &Fault) -> Value {
    match err.code.as_str() {
        "revision_conflict" => return read_scene(s, "revision_conflict",
            "Inspect the current scene and reconsider the change before using a fresh revision guard."),
        "project_revision_conflict" if context.is_string() => {
            if err.report.as_ref().is_some_and(|r| r["projectRevision"] == 0) {
                return schema_call(op, "project_revision_conflict",
                    "The project has no saved revision. Check the project name before creating one.");
            }
            return advice("project_revision_conflict",
                "Review the latest handoff and reconcile changes before saving.",
                "resume_project",json!({"project":context,"ifRevision":s.revision}));
        }
        "unknown_operation" => return unknown(op),
        _ => {}
    }

    let msg = err.message.as_str();
    if op == "discover_tools" && msg.starts_with("unknown tool ") {
        return unknown(context.as_str().unwrap_or_default());
    }
    if op == "transaction" {
        if let Some(step) = err.report.as_ref().filter(|r| r["index"].is_u64()) {
            let tool = step["op"]
                .as_str()
                .filter(|name| matches!(*name, "load" | "put" | "remove" | "edit"))
                .unwrap_or("transaction");
            let mut res = schema_call(tool,"transaction_step",
                "Correct the indexed step. Test the entire batch with dryRun enabled and keep the revision guard.");
            res["stepIndex"] = step["index"].clone();
            return res;
        }
    }
    if msg.starts_with("unknown part \"") && context["name"].is_string() {
        return corrections::part(s, context);
    }
    if msg.contains("unit must be m, mm, cm or in") {
        let mut res = schema_call(
            op,
            "unit",
            "Confirm the source length unit. Convert unsupported units before retrying.",
        );
        res["supportedUnits"] = json!(["m", "mm", "cm", "in"]);
        return res;
    }
    if msg.starts_with("scene limit is ") {
        return advice(
            "scene_limit",
            "Reduce the part count or lower mesh resolution.",
            "discover_tools",
            json!({"summary":true}),
        );
    }
    if op == "visual_review" {
        if let Some(res) = corrections::view(s, context) {
            return res;
        }
    }
    schema::explain(op, msg, &err.code)
}

pub(super) fn enrich(s: &Session, op: &str, context: &Value, fault: &mut Fault) {
    if let Some(report) = &fault.report {
        // Preserve opaque reports and more specific nested recovery advice.
        if !report.is_object() || report.get("recovery").is_some() {
            return;
        }
    }
    let hint = suggest(s, op, context, fault);
    fault.report.get_or_insert_with(|| json!({}))["recovery"] = hint;
}
