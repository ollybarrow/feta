//! The MCP catalogue also governs dispatch for JSON Lines. Each extension
//! supplies its own schema and handler together, so new names cannot drift.
mod search;

use super::{tool, Fault, Session};
use crate::protocol;
use serde_json::{json, Value};
use std::sync::LazyLock;

type Handler = fn(&Session, &str, Value) -> Result<Value, Fault>;

struct Extension {
    group: &'static str,
    schema: Value,
    handler: Handler,
}

static EXTRA: LazyLock<Vec<Extension>> = LazyLock::new(|| {
    let mut registered = Vec::new();
    let mut add = |group: &'static str, tools: Vec<Value>, handler: Handler| {
        for schema in tools {
            registered.push(Extension {
                group,
                schema,
                handler,
            });
        }
    };
    add("discovery", vec![tool(
        "discover_tools",
        "Find tools for a task. Search in plain English and read ranked names first. Use summary for group counts, details and limit for matches, or name for a full schema and examples.",
        json!({
            "name":{"type":"string","minLength":1},
            "query":{"type":"string","maxLength":4096,"description":"A task such as take the assembly apart, keywords or a tool name."},
            "mode":{"type":"string","enum":["smart","literal"],"default":"smart","description":"Rank task matches, or require every substring in catalogue order with literal."},
            "group":{"type":"string","description":"A group from the unfiltered result."},
            "summary":{"type":"boolean","description":"Return counts by group without the names."},
            "limit":{"type":"integer","minimum":1,"maximum":100,"description":"Maximum matches in this page. Omit to list all matches."},
            "offset":{"type":"integer","minimum":0,"description":"Skip this many matches. Continue with nextOffset if returned."},
            "probe":{"type":"boolean","description":"Check the configured local Open CASCADE Python environment."},
            "details":{"type":"boolean","description":"Include descriptions, required arguments, read-only hints and matched search terms."}
        }), &[])], discover);
    add(
        "spatial",
        super::spatial::descriptors(),
        super::spatial::run,
    );
    add(
        "structural",
        super::structural::descriptors(),
        super::structural::run,
    );
    add(
        "cad",
        crate::cad::tools::descriptors(),
        crate::cad::tools::run,
    );
    add(
        "agents",
        super::intelligence::descriptors(),
        super::intelligence::run,
    );
    add(
        "agents",
        super::project_memory::descriptors(),
        super::project_memory::run,
    );
    add("scene", super::units::descriptors(), super::units::run);
    add(
        "optimisation",
        super::variants::descriptors(),
        super::variants::run,
    );
    add(
        "delivery",
        super::delivery::descriptors(),
        super::delivery::run,
    );
    add(
        "fabrication",
        super::fabrication::descriptors(),
        super::fabrication::run,
    );
    add(
        "agents",
        super::workflows::descriptors(),
        super::workflows::run,
    );
    add(
        "components",
        super::components::descriptors(),
        super::components::run,
    );
    add(
        "profiles",
        super::profiles::descriptors(),
        super::profiles::run,
    );
    add(
        "construction",
        super::construction::descriptors(),
        super::construction::run,
    );
    add(
        "electrical",
        super::electrical::descriptors(),
        super::electrical::run,
    );
    add(
        "mechanics",
        super::mechanical::descriptors(),
        super::mechanical::run,
    );
    add(
        "modelling",
        super::modelling::descriptors(),
        super::modelling::run,
    );
    add(
        "print_design",
        super::print_design::descriptors(),
        super::print_design::run,
    );
    add(
        "feedback",
        super::feedback::descriptors(),
        super::feedback::run,
    );
    add(
        "physics",
        super::physics::descriptors(),
        super::physics::run,
    );
    add(
        "production",
        super::production::descriptors(),
        super::production::run,
    );
    add("vision", super::vision::descriptors(), super::vision::run);
    add(
        "coordination",
        super::coordination::descriptors(),
        super::coordination::run,
    );
    add(
        "part_library",
        super::part_library::descriptors(),
        super::part_library::run,
    );
    add("design", super::design::descriptors(), super::design::run);
    add(
        "disassembly",
        super::disassembly::descriptors(),
        super::disassembly::run,
    );
    registered
});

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
