//! First try turning to the requested orientation and sliding directly.
//! Introduce blockers lazily, rechecking every candidate against all pairs.
use super::{
    grid::Grid,
    layers::{Layers, Node},
    space::{Budget, Wall},
};
use std::array::from_fn;

pub(super) struct Leg<'a> {
    pub path: Vec<Node>,
    pub blocked: Option<Wall<'a>>,
}

fn direct(a: Node, b: Node) -> Vec<Node> {
    let mut node = a;
    let mut path = vec![node];
    while node.layer != b.layer {
        if node.layer < b.layer {
            node.layer += 1;
        } else {
            node.layer -= 1;
        }
        path.push(node);
    }
    if node.offset != b.offset {
        path.push(b);
    }
    path
}

pub(super) fn leg<'a>(
    a: Node,
    b: Node,
    layers: &Layers<'a>,
    budget: &mut Budget,
) -> Result<Leg<'a>, String> {
    let mut path = direct(a, b);
    let mut active = Vec::new();
    let mut blocked = None;
    let limits = layers.limits;
    loop {
        let mut block = None;
        for edge in path.windows(2) {
            let kind = edge[0].to(edge[1]);
            let walls = layers.walls(kind);
            if let Some(i) = budget.first(walls, edge[0].offset, edge[1].offset)? {
                block = Some((kind, walls[i]));
                break;
            }
        }
        let Some((kind, hit)) = block else {
            return Ok(Leg { path, blocked });
        };
        blocked.get_or_insert(hit);
        if active.len() >= 128 {
            return Err("too many route obstacles, add waypoints or narrow the selections".into());
        }
        active.push((kind, hit.bounds));
        let axes = from_fn(|i| {
            let mut axis = vec![a.offset[i], b.offset[i]];
            for (_, w) in &active {
                let step = layers.pad.max(w.magnitude() * 16. * f64::EPSILON);
                for v in [w.lo[i] - step, w.hi[i] + step] {
                    axis.push(v.clamp(limits.lo[i], limits.hi[i]));
                }
            }
            axis.sort_unstable_by(f64::total_cmp);
            axis.dedup();
            axis
        });
        path = Grid {
            axes,
            layers,
            walls: &active,
        }
        .solve(a, b, budget)
        .map_err(|why| format!("{why} (blocked by {:?} and {:?})", hit.moving, hit.fixed))?;
    }
}
