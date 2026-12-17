//! The MCP catalogue also governs dispatch for JSON Lines. Each extension
//! supplies its own schema and handler together, so new names cannot drift.
mod registry;
mod search;

use registry::EXTRA;
pub(super) use search::near;

use super::{Fault, Session};
use crate::protocol;
use serde_json::{json, Value};
use std::sync::LazyLock;

type Handler = fn(&Session, &str, Value) -> Result<Value, Fault>;

struct Extension {
    group: &'static str,
    schema: Value,
    handler: Handler,
}

pub(super) fn descriptors() -> Vec<Value> {
    EXTRA.iter().map(|item| item.schema.clone()).collect()
}

fn extension(name: &str) -> Option<&'static Extension> {
    static LOOKUP: LazyLock<std::collections::HashMap<&str, &Extension>> = LazyLock::new(|| {
        EXTRA
            .iter()
            .map(|item| (item.schema["name"].as_str().unwrap(), item))
            .collect()
    });
    LOOKUP.get(name).copied()
}

pub(super) fn run(s: &Session, name: &str, args: Value) -> Result<Value, Fault> {
    let item = extension(name).ok_or_else(|| format!("missing tool handler for {name}"))?;
    let mut output = (item.handler)(s, name, args)?;
    let fields = output
        .as_object_mut()
        .ok_or("tool returned a non-object result")?;
    fields.insert("revision".into(), json!(s.revision));
    Ok(output)
}

// Default to no hint when a tool can persist data, delegate work, or replace
// geometry. Even optional output paths must be treated as writes.
pub(crate) fn is_read_only(name: &str) -> bool {
    match name {
        "schema" | "tool_schema" | "inspect" | "preview" | "reverse" | "understand"
        | "parametric" | "animate" | "simulate_motion" => true,
        "remember_solution"
        | "save_project"
        | "learn_from_feedback"
        | "prepare_production"
        | "run_engineering_team"
        | "benchmark_agent"
        | "spawn_specialist"
        | "cad_build"
        | "cad_rebuild"
        | "run_engineering_loop"
        | "local_workflow"
        | "lod" => false,
        _ => extension(name).is_some(),
    }
}

fn group(name: &str) -> &'static str {
    if let Some(ext) = extension(name) {
        return ext.group;
    }
    match name {
        "schema" | "check_update" => "discovery",
        "history" | "undo" | "redo" | "transaction" => "history",
        "animate" | "simulate_motion" | "parametric" | "understand" => "motion",
        "wiring" | "electronics" | "assembly" | "print" | "tolerance" | "validate_tolerances" => {
            "engineering"
        }
        "preview" | "batch" | "export" => "delivery",
        _ => "scene",
    }
}

fn discover(_: &Session, _: &str, args: Value) -> Result<Value, Fault> {
    let mut report = json!({
        "units":{"scene":"m","sceneInput":["m","mm","cm","in"],"cad":"mm","motion":"m","up":"Y","components":"mm","profiles":"mm","print_design":"mm","modelling":"m","construction":"consistent input units",
            "design":"product dimensions in mm, scene and plan lengths in m","feedback":"mm","part_library":"mm",
            "production":"mm, scene in m","vision":"calibration in mm, scene in m","physics":"see solver schema","disassembly":"offsets in m, spacing and distances in mm"},
        "limits":{"inputBytes":protocol::MAX_INPUT,"parts":crate::session::MAX_PARTS,"vertices":crate::session::MAX_VERTICES},
        "capabilities":{"localWorkflows":super::workflows::enabled(),"gpu":cfg!(feature="gpu"),"live":cfg!(feature="live"),
            "specialistWorker":std::env::var_os("FETA_SPECIALIST_WORKER").map(std::path::PathBuf::from).is_some_and(|p|p.is_absolute() && p.is_file()),
            "memory":std::env::var_os("FETA_MEMORY_DIR").is_none_or(|s|s!="off")}
    });
    if args["probe"] == true {
        report["capabilities"]["openCascade"] = crate::cad::probe();
    }
    if let Some(name) = args["name"].as_str() {
        if ["group", "query", "offset", "limit", "summary", "mode"]
            .iter()
            .any(|&k| args.get(k).is_some())
        {
            return Err("use name alone for a schema, or query and group to search".into());
        }
        report["tool"] = protocol::descriptor(name)
            .ok_or_else(|| format!("unknown tool {name:?}. Omit name to list tools"))?
            .clone();
        report["group"] = json!(group(name));
        return Ok(report);
    }
    let summary = args["summary"] == true;
    if summary
        && (args.get("offset").is_some() || args.get("limit").is_some() || args["details"] == true)
    {
        return Err("summary cannot be combined with details or pagination".into());
    }
    let limit = match args.get("limit") {
        None => usize::MAX,
        Some(value) => value
            .as_u64()
            .filter(|n| (1..=100).contains(n))
            .ok_or("limit must be between 1 and 100")? as usize,
    };
    let offset = match args.get("offset") {
        None => 0,
        Some(value) => value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("offset must be a non-negative index")?,
    };
    let query = args["query"].as_str().unwrap_or_default();
    if query.chars().count() > 4096 {
        return Err("query exceeds 4096 characters".into());
    }
    let query = query.trim();
    let ranked = match args["mode"].as_str() {
        None | Some("smart") => !query.is_empty(),
        Some("literal") => false,
        _ => return Err("mode must be smart or literal".into()),
    };
    let matches = search::find(query, args["group"].as_str(), ranked);
    let total = matches.len();
    let mut counts = std::collections::BTreeMap::new();
    for hit in &matches {
        *counts.entry(hit.group).or_insert(0usize) += 1;
    }
    report["total"] = json!(total);
    report["counts"] = json!(counts);
    if summary {
        return Ok(report);
    }
    // A JSON object cannot preserve relevance order across groups. Return
    // the names once in page order, keeping metadata in the existing groups.
    let mut groups = std::collections::BTreeMap::<&str, Vec<Value>>::new();
    let mut names = Vec::new();
    for hit in matches.into_iter().skip(offset).take(limit) {
        let info = hit.info;
        let name = info["name"].as_str().unwrap();
        if ranked {
            names.push(name);
        }
        let item = if args["details"] == true {
            let required = info["inputSchema"]["required"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            let mut detail = json!({"name":name,"description":info["description"],"required":required,"readOnly":is_read_only(name)});
            if ranked {
                detail["matched"] = json!(hit.matched);
            }
            detail
        } else {
            json!(name)
        };
        groups.entry(hit.group).or_default().push(item);
    }
    if ranked {
        report["ranked"] = json!(names);
    }
    if offset.saturating_add(limit) < total {
        report["nextOffset"] = json!(offset + limit);
    }
    report["groups"] = json!(groups);
    Ok(report)
}
