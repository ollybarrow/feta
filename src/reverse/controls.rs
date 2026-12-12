//! Generate ordinary Feta parameter bindings. Scale factors preserve the fitted
//! residuals of every station, even across a set of repeated spokes.
use crate::{model::Shape, project::Snapshot};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) fn bind(model: &Snapshot, parts: &mut [Value]) -> Value {
    let mut parameters = json!({});
    let mut dimensions = vec![];
    let mut linked = BTreeMap::new();
    for g in model.groups.values().filter(|g| g.role == "spokes") {
        for n in &g.members {
            if let Some(wheel) = &g.parent {
                linked.insert(n.as_str(), format!("{wheel}.spokeScale"));
            }
        }
    }
    for (i, (p, info)) in model.scene.parts.iter().zip(parts).enumerate() {
        let prefix = format!("p{:03}", i + 1);
        let name = if p.name.starts_with('$') {
            format!("${}", p.name)
        } else {
            p.name.clone()
        };
        let mut controls = Vec::new();
        let mut add = |field: &str, default: f64, path: String, factor: Option<f64>| {
            let key = if field == "radiusScale" {
                linked.get(p.name.as_str()).cloned()
            } else {
                None
            }
            .unwrap_or_else(|| format!("{prefix}.{field}"));
            if !controls.contains(&key) {
                controls.push(key.clone());
            }
            parameters[&key] = json!(default);
            let reference = format!("${key}");
            let value = match factor {
                Some(x) => json!({"$mul":[x,reference]}),
                None => json!(reference),
            };
            dimensions.push(json!({"part":name,"path":format!("/shape/{path}"),"value":value}));
        };
        let axis = ["x", "y", "z"];
        match &p.shape {
            Shape::Box { size, .. } | Shape::Ellipsoid { radii: size, .. } => {
                let field = if matches!(p.shape, Shape::Box { .. }) {
                    "size"
                } else {
                    "radii"
                };
                for j in 0..3 {
                    add(axis[j], size[j], format!("{field}/{j}"), None);
                }
            }
            Shape::Lathe(l) => {
                for (k, [z, r]) in l.profile.iter().enumerate() {
                    if *r > 0. {
                        add("radiusScale", 1., format!("profile/{k}/1"), Some(*r));
                    }
                    if *z != 0. {
                        add("lengthScale", 1., format!("profile/{k}/0"), Some(*z));
                    }
                }
            }
            Shape::Loft { rings, .. } => {
                for (k, ring) in rings.iter().enumerate() {
                    for j in 0..2 {
                        add(
                            "radiusScale",
                            1.,
                            format!("rings/{k}/radius/{j}"),
                            Some(ring.radius[j]),
                        );
                    }
                }
            }
            Shape::RadialPattern(pattern) => {
                add("count", pattern.count as f64, "count".into(), None);
            }
            Shape::MeshBuffer(_) => {
                for (j, a) in axis.iter().enumerate() {
                    add(&format!("{a}Scale"), 1., format!("scale/{j}"), None);
                }
            }
            _ => {}
        }
        info["controls"] = json!(controls);
    }
    json!({"parameters":parameters,"dimensions":dimensions})
}
