//! A whole-model merge preserves authored part order, including the order of
//! translucent meshes. The initial list is in target order, with incoming
//! additions appended. This is the tie break for unrelated simultaneous inserts.
use super::{reconcile, Snapshot};
use crate::model::Part;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
struct Node {
    original: bool,
    incoming: usize,
    next: Vec<usize>,
}

fn before(nodes: &mut [Node], a: usize, b: usize) {
    nodes[a].next.push(b);
    nodes[b].incoming += 1;
}

// Constrain each insertion between the runs of original parts on either side.
// Only the reconciled order should constrain pairs of original parts.
fn insertions(nodes: &mut [Node], order: &[usize]) {
    let mut previous = None;
    let mut start = 0;
    for (i, &part) in order.iter().enumerate() {
        if let Some(added) = previous {
            before(nodes, added, part);
        }
        if !nodes[part].original {
            for &earlier in &order[start..i] {
                before(nodes, earlier, part);
            }
            previous = Some(part);
            start = i + 1;
        }
    }
}

pub(super) fn merge(
    base: &Snapshot,
    ours: &Snapshot,
    theirs: &Snapshot,
    parts: &mut [Part],
) -> Result<(), String> {
    let ids: BTreeMap<_, _> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.clone(), i))
        .collect();
    let surviving = |s: &Snapshot| {
        s.scene
            .parts
            .iter()
            .filter_map(|p| ids.get(&p.name).copied())
            .collect::<Vec<_>>()
    };
    let (initial, left, right) = (surviving(base), surviving(ours), surviving(theirs));
    let mut nodes = vec![Node::default(); parts.len()];
    for &i in &initial {
        nodes[i].original = true;
    }
    let original = |v: &[usize]| {
        v.iter()
            .copied()
            .filter(|&i| nodes[i].original)
            .collect::<Vec<_>>()
    };
    let (a, b) = (original(&left), original(&right));
    let spine = reconcile("part order", &initial, &a, &b)?;
    for pair in spine.windows(2) {
        before(&mut nodes, pair[0], pair[1]);
    }
    insertions(&mut nodes, &left);
    insertions(&mut nodes, &right);

    let mut ready: BTreeSet<_> = (0..nodes.len())
        .filter(|&i| nodes[i].incoming == 0)
        .collect();
    let mut ranks = vec![0; nodes.len()];
    for rank in 0..nodes.len() {
        let i = ready
            .pop_first()
            .ok_or("merge conflict on part insertion order, no revision written")?;
        ranks[i] = rank;
        for j in std::mem::take(&mut nodes[i].next) {
            nodes[j].incoming -= 1;
            if nodes[j].incoming == 0 {
                ready.insert(j);
            }
        }
    }
    parts.sort_by_key(|p| ranks[ids[&p.name]]);
    Ok(())
}
