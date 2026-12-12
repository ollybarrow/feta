//! Infer semantic membership on the original instances, without splitting
//! the geometry into separate parts just to reflect their potential motion.
use crate::{
    mechanics,
    model::{math::*, Mesh, Shape},
    project::{Group, Snapshot},
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn spoke(m: &Mesh, center: V, axis: V, r: f64) -> bool {
    let (mut low, mut high) = (f64::INFINITY, 0f64);
    for p in &m.positions {
        let d = sub(p.map(f64::from), center);
        let radial = (dot(d, d) - dot(d, axis).powi(2)).max(0.).sqrt() / r;
        low = low.min(radial);
        high = high.max(radial);
    }
    low < 0.44 && high > 0.55 && high < 0.94
}
fn names(j: &Value) -> Vec<String> {
    j["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some(s.as_str()?.strip_prefix("part:")?.to_owned()))
        .collect()
}
pub(super) fn infer(s: &mut Snapshot, ms: &[Mesh]) -> Value {
    let (assembly, plan) = match mechanics::analyze(ms) {
        Ok(v) => v,
        Err(e) => return json!({"recognized":false,"warnings":[e]}),
    };
    let Some(plan) = plan else { return assembly };
    let ids: BTreeMap<_, _> = ms
        .iter()
        .enumerate()
        .map(|(i, m)| (m.name.as_str(), i))
        .collect();
    for j in plan["joints"].as_array().into_iter().flatten() {
        let Some(id) = j["id"].as_str() else { continue };
        let mut group = Group {
            role: j["kind"].as_str().unwrap_or("assembly").into(),
            members: names(j),
            parent: j["parent"].as_str().map(String::from),
            locked: false,
        };
        if let Some(feature) = assembly["features"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["id"] == id || x["kind"] == id)
        {
            group.role = feature["kind"].as_str().unwrap_or("assembly").into();
            if group.role == "wheel" {
                if let (Ok(c), Ok(a), Some(r)) = (
                    serde_json::from_value(feature["center"].clone()),
                    serde_json::from_value(feature["axis"].clone()),
                    feature["radius"].as_f64(),
                ) {
                    let members: Vec<_> = group
                        .members
                        .iter()
                        .filter(|n| {
                            let i = ids[n.as_str()];
                            matches!(s.scene.parts[i].shape, Shape::Lathe(_) | Shape::Loft { .. })
                                && spoke(&ms[i], c, a, r)
                        })
                        .cloned()
                        .collect();
                    if members.len() >= 3 {
                        s.groups.insert(
                            format!("{id}.spokes"),
                            Group {
                                role: "spokes".into(),
                                members,
                                parent: Some(id.into()),
                                locked: false,
                            },
                        );
                    }
                }
            }
        }
        s.groups.insert(id.into(), group);
    }
    assembly
}
