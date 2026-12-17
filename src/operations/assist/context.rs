//! Window the report before measuring rows. Large source meshes, materials
//! and images never need to cross the protocol to explain a small change.
mod rows;
pub(super) use rows::kind;

use crate::{
    model::{Scene, Unit},
    operations::{tool, Fault},
    session::Session,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn descriptor() -> Value {
    let mut descriptor = tool(
        "scene_context",
        "Get a compact scene summary of part names, shape types and measured world-space centers and sizes. Pass a baseline scene for changes only. Use nextOffset to page through matches.",
        json!({
            "scene":{"type":"object","description":"Use this scene instead of the active session."},
            "baseline":{"type":"object","description":"Earlier scene to compare with the current one, matching parts by exact name."},
            "parts":{"type":"array","items":{"type":"string","minLength":1,"maxLength":128},"uniqueItems":true,"minItems":1,"maxItems":1024,"description":"Restrict to these names in either scene."},
            "changesOnly":{"type":"boolean","description":"Omit unchanged parts. Defaults to true with a baseline and false otherwise."},
            "unit":{"type":"string","enum":["mm","cm","m","in"],"default":"mm"},
            "limit":{"type":"integer","minimum":1,"maximum":100,"default":12},
            "offset":{"type":"integer","minimum":0,"description":"Skip this many matches in name order."},
            "maxBytes":{"type":"integer","minimum":1024,"maximum":65536,"default":4096,"description":"Byte ceiling for the compact JSON parts array, excluding the surrounding report."}
        }),
        &[],
    );
    descriptor["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Panel","unit":"mm","parts":[
            {"name":"cover","shape":{"type":"box","size":[12,16,2],"center":[30,-28,9]}}
        ]},"parts":["cover"]
    }]);
    descriptor
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    scene: Option<Scene>,
    baseline: Option<Scene>,
    parts: Option<Vec<String>>,
    changes_only: Option<bool>,
    unit: Option<Unit>,
    limit: Option<usize>,
    max_bytes: Option<usize>,
    #[serde(default)]
    offset: usize,
}

fn load(scene: Scene) -> Result<Session, Fault> {
    let mut session = Session::default();
    session.load(scene)?;
    Ok(session)
}

pub(super) fn run(s: &Session, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let changes_only = req.changes_only.unwrap_or(req.baseline.is_some());
    if changes_only && req.baseline.is_none() {
        return Err("changesOnly requires a baseline scene".into());
    }
    let limit = req.limit.unwrap_or(12);
    let budget = req.max_bytes.unwrap_or(4096);
    if !(1..=100).contains(&limit) || !(1024..=65536).contains(&budget) {
        return Err("expected limit 1..100 and maxBytes 1024..65536".into());
    }
    let supplied = req.scene.map(load).transpose()?;
    let baseline = req.baseline.map(load).transpose()?;
    let current = supplied.as_ref().unwrap_or(s);
    let now = rows::index(current);
    let before = baseline.as_ref().map(rows::index).unwrap_or_default();
    let names = if let Some(parts) = &req.parts {
        let set: BTreeSet<_> = parts.iter().map(String::as_str).collect();
        if set.is_empty() || parts.len() > 1024 || set.len() != parts.len() {
            return Err("parts must contain 1..1024 distinct names".into());
        }
        for &name in &set {
            if !now.contains_key(name) && !before.contains_key(name) {
                return Err(format!("unknown part {name:?}").into());
            }
        }
        set
    } else {
        now.keys().chain(before.keys()).copied().collect()
    };

    let unit = req.unit.unwrap_or(Unit::Mm);
    // Relative scene order can change the front surface for tied depths.
    // Insertions or removals on their own do not count as a reordering.
    let mut order: Vec<_> = names
        .iter()
        .filter_map(|name| Some((before.get(name)?.position, now.get(name)?.position)))
        .collect();
    order.sort_unstable();
    let mut counts = BTreeMap::new();
    let mut total = 0;
    let mut parts = Vec::new();
    let mut bytes = 2; // Array brackets and, below, commas between rows.
    let mut full = false;
    for name in names {
        let row = rows::Row {
            current: now.get(name),
            previous: before.get(name),
        };
        let change = baseline.as_ref().map(|_| row.change());
        if let Some(label) = change {
            *counts.entry(label).or_insert(0usize) += 1;
            if changes_only && label == "unchanged" {
                continue;
            }
        }
        total += 1;
        if total <= req.offset || full || parts.len() == limit {
            continue;
        }
        let item = row.describe(name, unit, change);
        let cost = serde_json::to_vec(&item)?.len() + usize::from(!parts.is_empty());
        if bytes + cost > budget {
            if parts.is_empty() {
                return Err("increase maxBytes to fit one part".into());
            }
            // Do not skip a long name to fit smaller rows, or continuation
            // by offset could silently drop that part.
            full = true;
            continue;
        }
        bytes += cost;
        parts.push(item);
    }
    if req.offset > total {
        return Err("offset exceeds the matching part count".into());
    }
    let next = req.offset + parts.len();
    let mut report = json!({
        "name":current.summary()["name"],"scenePartCount":now.len(),"unit":unit,
        "offset":req.offset,"total":total,"parts":parts,"partsBytes":bytes,
        "truncated":next<total
    });
    if next < total {
        report["nextOffset"] = json!(next);
    }
    if let Some(base) = &baseline {
        report["baselineName"] = base.summary()["name"].take();
        report["counts"] = json!(counts);
        report["orderChanged"] = json!(!order.iter().map(|&(_, i)| i).is_sorted());
    }
    Ok(report)
}
