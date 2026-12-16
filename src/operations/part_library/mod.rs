//! Offline catalogues. Each call can include an additional batch of user
//! specifications. Neither a lookup nor an import mutates the session.
mod catalog;
mod design;
mod specs;

use super::{tool, Fault};
use crate::session::Session;
use catalog::{Part, LIBRARY};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const KINDS: &[&str] = &["bearing", "motor", "connector", "electronics"];
const LICENSE: &str = "KiCad Community © 2025. Placement index adapted from KiCad libraries 9.0.2. CC BY-SA 4.0 with the KiCad design exception. https://www.kicad.org/libraries/license/";
const TIMKEN: &str = "https://www.timken.com/resources/deep-groove-ball-bearing-catalog/";

fn descriptor(name: &str, about: &str, fields: Value, required: &[&str], example: Value) -> Value {
    let mut item = tool(name, about, fields, required);
    item["inputSchema"]["examples"] = json!([example]);
    item
}

pub(super) fn descriptors() -> Vec<Value> {
    let additional = specs::schema();
    let length = json!({"type":"number","minimum":0.001,"maximum":10000});
    vec![
        descriptor("search_parts", "Search the local component library by part number, source brand, package or dimensions. KiCad results specify a PCB courtyard envelope, not a body height. Pass the returned id to model_part.",
        json!({
            "query":{"type":"string","maxLength":128,"description":"All words must match. Includes IDs, publisher, part number, family and footprint."},
            "kind":{"type":"string","enum":KINDS},
            "brand":{"type":"string","minLength":1,"maxLength":60,"description":"Exact brand or datasheet publisher, ignoring case."},
            "maxWidthMm":length, "maxDepthMm":length,
            "maxHeightMm":{"type":"number","minimum":0.001,"maximum":10000,"description":"Maximum total height, excluding records with unknown height."},
            "boreMm":length, "shaftMm":length,
            "padCount":{"type":"integer","minimum":1,"maximum":512,"description":"Number of labelled pads, including shared labels."},
            "offset":{"type":"integer","minimum":0,"maximum":1000000,"default":0},
            "limit":{"type":"integer","minimum":1,"maximum":50,"default":10},
            "specs":additional
        }), &[],json!({"kind":"bearing","boreMm":8,"limit":5})),
        descriptor("model_part","Generate an editable CAD envelope from a search_parts id. For KiCad, supply a measured heightMm to extrude the placement bounds or omit for a sketch. Includes source links and pad positions when available.",
        json!({"id":{"type":"string","minLength":1,"maxLength":160},"heightMm":length,"specs":additional}),
        &["id"],json!({"id":"timken:608"})),
        descriptor("import_part_specs","Validate a batch of transcribed datasheet dimensions and source links. Reuse the returned specs with search_parts or model_part. No network requests or persistent writes.",
        json!({"specs":additional}), &["specs"],
        json!({"specs":[{"kind":"bearing","brand":"Timken","partNumber":"608","sourceUrl":TIMKEN,
            "dimensionsMm":{"bore":8,"outside":22,"width":7}}]})),
    ]
}

fn bounded(a: &Value, key: &str, min: u64, max: u64, default: u64) -> Result<usize, Fault> {
    let Some(value) = a.get(key) else {
        return Ok(default as usize);
    };
    value
        .as_u64()
        .filter(|n| (min..=max).contains(n))
        .map(|n| n as usize)
        .ok_or_else(|| format!("{key} must be an integer between {min} and {max}").into())
}

fn search(a: &Value, additional: &[Part]) -> Result<Value, Fault> {
    let limit = bounded(a, "limit", 1, 50, 10)?;
    let offset = bounded(a, "offset", 0, 1_000_000, 0)?;
    let pads = bounded(a, "padCount", 1, 512, 0)?;
    let query = a["query"].as_str().unwrap_or_default();
    if query.chars().count() > 128 {
        return Err("at most 128 query characters".into());
    }
    let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    let kind = a["kind"].as_str();
    if kind.is_some_and(|k| !KINDS.contains(&k)) {
        return Err("unknown part kind".into());
    }
    let brand = a["brand"].as_str();
    if brand.is_some_and(|s| s.trim().is_empty() || s.chars().count() > 60) {
        return Err("supply a nonempty brand up to 60 characters".into());
    }
    let dimension = |key: &str| a.get(key).map(|v| specs::mm(key, v)).transpose();
    let max_width = dimension("maxWidthMm")?;
    let max_depth = dimension("maxDepthMm")?;
    let max_height = dimension("maxHeightMm")?;
    let bore = dimension("boreMm")?;
    let shaft = dimension("shaftMm")?;
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total = 0;
    let mut matches = Vec::new();
    for part in LIBRARY.values().chain(additional) {
        if kind.is_some_and(|k| k != part.kind)
            || brand.is_some_and(|s| !part.brand.eq_ignore_ascii_case(s))
            || !words.iter().all(|w| part.keywords.contains(w))
            || (pads > 0
                && part
                    .layout
                    .as_ref()
                    .is_none_or(|layout| layout.pads.len() != pads))
            || bore.is_some_and(|x| part.number("bore") != Some(x))
            || shaft.is_some_and(|x| part.number("shaft") != Some(x))
        {
            continue;
        }
        let (w, d, h) = part.size();
        if max_width.is_some_and(|x| w > x)
            || max_depth.is_some_and(|x| d > x)
            || max_height.is_some_and(|x| h.is_none_or(|h| h > x))
        {
            continue;
        }
        if total >= offset && matches.len() < limit {
            matches.push(part.info());
        }
        *counts.entry(part.kind).or_default() += 1;
        total += 1;
    }
    let mut out = json!({"total":total,"counts":counts,"offset":offset,"parts":matches,"attribution":LICENSE});
    if offset + limit < total {
        out["nextOffset"] = json!(offset + limit);
    }
    Ok(out)
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let additional = specs::parse(&args)?;
    match op {
        "search_parts" => search(&args, &additional),
        "import_part_specs" => Ok(
            json!({"specs":args["specs"], "parts":additional.iter().map(Part::info).collect::<Vec<_>>(),
            "count":additional.len(),"stored":false,"assumptions":["User-transcribed values. Verify against the original drawings."]}),
        ),
        "model_part" => {
            let id = args["id"].as_str().ok_or("expected a part id")?;
            let part=LIBRARY.get(id).or_else(||additional.iter().find(|p|p.id==id))
                .ok_or("unknown part id. Use search_parts and include the original specs for user parts")?;
            let height = args
                .get("heightMm")
                .map(|value| specs::mm("heightMm", value))
                .transpose()?;
            design::build(s, part, height)
        }
        _ => Err("unknown component library request".into()),
    }
}
