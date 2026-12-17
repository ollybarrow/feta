//! Ground a short English selection in active scene names and geometry.
mod holes;
mod matching;
mod terms;

use crate::{
    collision::bvh::Bounds,
    model::{
        math::{add, scale, V},
        Mesh, Scene,
    },
    operations::{tool, Fault},
    session::Session,
};
use matching::Search;
use serde::Deserialize;
use serde_json::{json, Value};
use terms::words;

pub(super) fn descriptor() -> Value {
    let mut d = tool("select_parts",
        "Select named parts by description, shape and position, such as mounting holes behind the display. Reports ambiguity and evidence. Axes are world XYZ with Y up and +Z in front.",
        json!({
            "query":{"type":"string","minLength":1,"maxLength":256,"description":"Name or keywords. Optional relation to one named part: behind, in front of, above, below, left of, right of."},
            "scene":{"type":"object","description":"Optional inline Feta scene instead of the current model."},
            "limit":{"type":"integer","minimum":1,"maximum":32,"default":8},
            "offset":{"type":"integer","minimum":0,"maximum":512,"default":0}
        }), &["query"]);
    d["inputSchema"]["examples"] = json!([{"query":"buttons below the screen","scene":{
    "version":1,"name":"Panel","unit":"mm","parts":[
        {"name":"display","shape":{"type":"box","size":[60,32,3]}},
        {"name":"key.mode","shape":{"type":"box","size":[5,5,3],"center":[0,-25,0]}}
    ]}}]);
    d
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    query: String,
    scene: Option<Scene>,
    limit: Option<usize>,
    offset: Option<usize>,
}

fn center(mesh: &Mesh) -> V {
    let b = Bounds::of(
        mesh.indices
            .iter()
            .map(|&i| mesh.positions[i as usize].map(f64::from)),
    );
    scale(add(b.low, b.high), 0.5)
}

fn anchors<'a>(meshes: &[&'a Mesh], text: &str) -> Vec<&'a Mesh> {
    let exact: Vec<_> = meshes
        .iter()
        .copied()
        .filter(|m| m.name.to_lowercase() == text)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let wanted = words(text);
    meshes
        .iter()
        .copied()
        .filter(|m| !wanted.is_empty() && wanted.is_subset(&words(&m.name)))
        .collect()
}

pub(super) fn run(active: &Session, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let (limit, offset) = (req.limit.unwrap_or(8), req.offset.unwrap_or(0));
    if !(1..=32).contains(&limit) || offset > 512 || req.query.chars().count() > 256 {
        return Err("expected limit 1..32, offset 0..512 and query up to 256 characters".into());
    }
    let mut supplied = Session::default();
    let s = if let Some(scene) = req.scene {
        supplied.load(scene)?;
        &supplied
    } else {
        active
    };
    let meshes = s.meshes();
    if meshes.is_empty() {
        return Err("load a scene or supply scene to select_parts".into());
    }
    let query = req
        .query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let (subject, relation) = if meshes.iter().any(|m| m.name.to_lowercase() == query) {
        (query.as_str(), None)
    } else {
        terms::split(&query)
    };
    let mut terms = words(subject);
    if terms.is_empty() && meshes.iter().any(|m| m.name.to_lowercase() == subject) {
        terms.insert(subject.to_string());
    }
    let wildcard = relation.is_some() && matches!(subject, "parts" | "part" | "all parts");
    if terms.is_empty() && !wildcard {
        return Err("query needs a part name, shape or descriptive term".into());
    }
    let mut search = Search {
        subject,
        terms,
        budget: 300_000,
        skipped: 0,
    };
    let mut result = json!({"matches":[],"total":0,"truncated":false,"ambiguous":false});
    let mut anchor = None;
    if let Some(r) = &relation {
        let options = anchors(&meshes, r.reference);
        result["reference"] = json!({"relation":r.phrase,"query":r.reference,"count":options.len(),
            "candidates":options.iter().take(8).map(|m|&m.name).collect::<Vec<_>>()});
        let &[m] = options.as_slice() else {
            result["ambiguous"] = json!(options.len() > 1);
            result["guidance"] = json!("Use one exact reference name.");
            return Ok(result);
        };
        let target = center(m);
        result["reference"]["centerM"] = json!(target);
        anchor = Some((&m.name, r, target));
    }
    let mut matches = Vec::new();
    for m in meshes {
        if anchor.is_some_and(|(name, _, _)| *name == m.name) {
            continue;
        }
        let accepts = |p| anchor.is_none_or(|(_, r, target)| r.accepts(p, target));
        if let Some((score, item)) = search.candidate(
            m,
            &s.part(&m.name).expect("session mesh has source").shape,
            accepts,
        ) {
            matches.push((std::cmp::Reverse(score), m.name.as_str(), item));
        }
    }
    matches.sort_unstable_by_key(|(score, name, _)| (*score, *name));
    let total = matches.len();
    let end = offset + limit;
    result["total"] = json!(total);
    result["ambiguous"] = json!(
        total > 1
            || matches
                .iter()
                .any(|(_, _, m)| m["featureCount"].as_u64().unwrap_or(0) > 1)
    );
    result["truncated"] = json!(end < total);
    if end < total {
        result["nextOffset"] = json!(end);
    }
    if search.skipped > 0 {
        result["skippedMeshes"] = json!(search.skipped);
    }
    result["matches"] = Value::Array(
        matches
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, _, v)| v)
            .collect(),
    );
    Ok(result)
}
