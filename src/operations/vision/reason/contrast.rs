//! Adjacent owners can look like a single surface even when both have ample
//! visible area. Measure their screen-space boundary, excluding the background.
use super::{Diagnostics, EMPTY};
use crate::model::Mesh;
use serde_json::{json, Value};
use std::collections::BTreeMap;

struct Edge {
    samples: usize,
    sum: usize,
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

pub(super) fn check(d: &Diagnostics, meshes: &[&Mesh], minimum: u8) -> Value {
    let r = &d.raster;
    let mut edges = BTreeMap::new();
    let mut sample = |a: usize, b: usize| {
        let (first, second) = (r.pixels[a], r.pixels[b]);
        if first == second || first == EMPTY || second == EMPTY {
            return;
        }
        let key = (first.min(second), first.max(second));
        let edge = edges.entry(key).or_insert(Edge {
            samples: 0,
            sum: 0,
            left: r.size,
            right: 0,
            top: r.size,
            bottom: 0,
        });
        edge.samples += 1;
        edge.sum += (0..3)
            .map(|k| d.shaded[a][k].abs_diff(d.shaded[b][k]) as usize)
            .max()
            .unwrap();
        edge.left = edge.left.min(a % r.size);
        edge.top = edge.top.min(a / r.size);
        edge.right = edge.right.max(b % r.size + 1);
        edge.bottom = edge.bottom.max(b / r.size + 1);
    };
    for i in 0..r.pixels.len() {
        if i % r.size + 1 < r.size {
            sample(i, i + 1);
        }
        if i + r.size < r.pixels.len() {
            sample(i, i + r.size);
        }
    }
    let mut tested = 0;
    let mut failures = Vec::new();
    for (pair, edge) in edges {
        // Ignore isolated pixel contacts.
        if edge.samples < 4 {
            continue;
        }
        tested += 1;
        if edge.sum < usize::from(minimum) * edge.samples {
            failures.push((edge.sum as f64 / edge.samples as f64, pair, edge));
        }
    }
    failures.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| b.2.samples.cmp(&a.2.samples))
    });
    let count = failures.len();
    let weak: Vec<_> = failures
        .into_iter()
        .take(16)
        .map(|(mean, (a, b), edge)| {
            json!({
                "parts":[meshes[a].name,meshes[b].name],"samples":edge.samples,"meanContrast":mean,
                "bounds":[edge.left,edge.top,edge.right-edge.left,edge.bottom-edge.top]
            })
        })
        .collect();
    json!({"minimum":minimum,"testedPairs":tested,"weakPairs":weak,"weakPairCount":count,
        "pass":count==0,"truncated":count>16,
        "guidance":"For parts that should be distinct, inspect the boundary and adjust colour, relief or viewing angle. Adjacent pixels do not prove physical contact."})
}
