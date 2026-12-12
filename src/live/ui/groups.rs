//! Cluster nearby parts of the same component into short, parallel build steps.
#[cfg(test)]
mod tests;

use feta::inspect::LivePart;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, PartialEq)]
pub(super) struct Group {
    pub owner: Option<usize>,
    pub indices: Vec<usize>,
    pub center: [f32; 3],
    pub extent: [f32; 3],
}

impl Group {
    fn new(owner: Option<usize>, indices: Vec<usize>, nodes: &[LivePart]) -> Self {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &index in &indices {
            let node = &nodes[index];
            for k in 0..3 {
                lo[k] = lo[k].min(node.center[k] - node.extent[k] * 0.5);
                hi[k] = hi[k].max(node.center[k] + node.extent[k] * 0.5);
            }
        }
        Self {
            owner,
            indices,
            center: std::array::from_fn(|k| lo[k] * 0.5 + hi[k] * 0.5),
            extent: std::array::from_fn(|k| hi[k] - lo[k]),
        }
    }
}

pub(super) fn groups(nodes: &[LivePart], owners: &HashMap<String, usize>) -> Vec<Group> {
    let mut lanes = BTreeMap::<_, Vec<_>>::new();
    for (index, node) in nodes.iter().enumerate() {
        lanes
            .entry(owners.get(&node.name).copied())
            .or_default()
            .push(index);
    }
    // Small scenes reveal most parts separately. Larger ones batch the detail.
    let scale = (nodes.len() as f32 / 100.).cbrt();
    let mut out = vec![];
    for (owner, mut indices) in lanes {
        let count = (indices.len() as f32 / (1. + scale * scale))
            .round()
            .max(1.) as usize;
        let start = out.len();
        cluster(nodes, &mut indices, owner, count, &mut out);
        order(&mut out[start..], nodes);
    }
    out
}

fn cluster(
    nodes: &[LivePart],
    ids: &mut [usize],
    owner: Option<usize>,
    target: usize,
    out: &mut Vec<Group>,
) {
    if target == 1 {
        out.push(Group::new(owner, ids.to_vec(), nodes));
        return;
    }
    // Bound pairwise work for imported GLBs by first dividing along the
    // widest axis of part centers. Equal positions retain an index tie-break.
    if ids.len() > 128 {
        let span = |k: usize| {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for &i in ids.iter() {
                lo = lo.min(nodes[i].center[k]);
                hi = hi.max(nodes[i].center[k]);
            }
            hi - lo
        };
        let axis = (0..3).max_by(|&a, &b| span(a).total_cmp(&span(b))).unwrap();
        let mid = ids.len() / 2;
        ids.select_nth_unstable_by(mid, |&a, &b| {
            nodes[a].center[axis]
                .total_cmp(&nodes[b].center[axis])
                .then(a.cmp(&b))
        });
        let (a, b) = ids.split_at_mut(mid);
        cluster(nodes, a, owner, target / 2, out);
        cluster(nodes, b, owner, target - target / 2, out);
        return;
    }
    ids.sort_unstable();
    let mut pairs = Vec::new();
    for (a, &i) in ids.iter().enumerate() {
        for (b, &j) in ids[..a].iter().enumerate() {
            pairs.push((cost(&nodes[i], &nodes[j]), a, b));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut labels: Vec<_> = (0..ids.len()).collect();
    let mut sizes = vec![1; ids.len()];
    let mut remaining = ids.len();
    // Limit chaining along tightly spaced runs of screws or spokes. Doubling
    // the capacity ensures even the two smallest clusters can always merge.
    let cap = (ids.len() + ids.len() / 4).div_ceil(target);
    for limit in [cap, 2 * cap] {
        for &(_, i, j) in &pairs {
            if remaining == target {
                break;
            }
            let (a, b) = (labels[i], labels[j]);
            if a != b && sizes[a] + sizes[b] <= limit {
                for label in &mut labels {
                    if *label == b {
                        *label = a;
                    }
                }
                sizes[a] += sizes[b];
                remaining -= 1;
            }
        }
    }
    let mut bundles = BTreeMap::<_, Vec<_>>::new();
    for (label, &id) in labels.into_iter().zip(ids.iter()) {
        bundles.entry(label).or_default().push(id);
    }
    out.extend(
        bundles
            .into_values()
            .map(|ids| Group::new(owner, ids, nodes)),
    );
}

fn cost(a: &LivePart, b: &LivePart) -> f32 {
    let mut d = 0.;
    for k in 0..3 {
        let delta = (a.center[k] - b.center[k]).abs();
        let gap = (delta - (a.extent[k] + b.extent[k]) * 0.5).max(0.);
        d += delta * delta + 4. * gap * gap;
    }
    if let (Some((aa, x)), Some((bb, y))) = (a.name.rsplit_once('.'), b.name.rsplit_once('.')) {
        if aa == bb {
            let serial = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
            d *= if serial(x) && serial(y) { 0.1 } else { 0.65 };
        }
    }
    d
}

fn order(groups: &mut [Group], nodes: &[LivePart]) {
    // Rank by actual part bulk with a bias toward the owner's earlier shapes.
    // This keeps late, widely spaced trim from dominating whole structures.
    let ids = groups.iter().flat_map(|g| &g.indices).copied();
    let first = ids.clone().min().unwrap_or_default();
    let span = (ids.max().unwrap_or_default() - first).max(1) as f32;
    let bulk = |group: &Group| {
        group
            .indices
            .iter()
            .map(|&i| {
                let [x, y, z] = nodes[i].extent;
                let size = (x * y + y * z + z * x).sqrt() + 0.1 * (x + y + z);
                size / (1. + 1.5 * (i - first) as f32 / span)
            })
            .fold(0., f32::max)
    };
    groups.sort_by_cached_key(|g| (std::cmp::Reverse(bulk(g).to_bits()), g.indices[0]));
    // Spread the first simultaneous cursors across the largest assemblies.
    for i in 1..groups.len().min(5) {
        let score = |g: &Group| {
            let separation = groups[..i]
                .iter()
                .map(|p| {
                    (0..3)
                        .map(|k| (g.center[k] - p.center[k]).abs())
                        .sum::<f32>()
                })
                .fold(f32::INFINITY, f32::min);
            let size = bulk(g);
            size * (0.1 * size + separation)
        };
        let best = (i..groups.len())
            .max_by(|&a, &b| score(&groups[a]).total_cmp(&score(&groups[b])))
            .unwrap();
        groups[i..=best].rotate_right(1);
    }
}
