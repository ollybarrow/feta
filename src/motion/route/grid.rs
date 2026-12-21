//! Sparse A* over XYZ and discrete orientations. Only one coordinate
//! changes per edge, so every turn is in place and every slide is rigid.
use super::layers::{Layers, Move, Node};
use super::space::{Bounds, Budget};
use std::{
    array::from_fn,
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

type Index = [usize; 4];

pub(super) struct Grid<'a> {
    pub axes: [Vec<f64>; 3],
    pub layers: &'a Layers<'a>,
    pub walls: &'a [(Move, Bounds)],
}
impl Grid<'_> {
    fn point(&self, node: Index) -> Node {
        Node {
            offset: from_fn(|i| self.axes[i][node[i]]),
            layer: node[3],
        }
    }
    fn index(&self, point: Node) -> Index {
        let [x, y, z]: [usize; 3] =
            from_fn(|i| self.axes[i].partition_point(|&n| n < point.offset[i]));
        [x, y, z, point.layer]
    }
    fn free(&self, a: Node, b: Node, budget: &mut Budget) -> Result<bool, String> {
        budget.probe(self.walls.len())?;
        let kind = a.to(b);
        Ok(!self
            .walls
            .iter()
            .any(|(k, w)| *k == kind && w.entry(a.offset, b.offset).is_some()))
    }
    fn distance(&self, a: Node, b: Node) -> f64 {
        let travel = (0..3)
            .map(|i| (a.offset[i] - b.offset[i]).abs())
            .sum::<f64>();
        travel + self.layers.turn_cost(a.layer, b.layer)
    }

    pub fn solve(&self, a: Node, b: Node, budget: &mut Budget) -> Result<Vec<Node>, String> {
        let start = self.index(a);
        let end = self.index(b);
        let mut best = HashMap::from([(start, (0_f64, start))]);
        // All costs are finite and nonnegative, so their bits sort numerically.
        let mut open = BinaryHeap::from([Reverse((0u64, 0u64, start))]);
        let dimensions = [
            self.axes[0].len(),
            self.axes[1].len(),
            self.axes[2].len(),
            self.layers.angles.len(),
        ];
        while let Some(Reverse((_, cost, node))) = open.pop() {
            let cost = f64::from_bits(cost);
            if best[&node].0 < cost {
                continue;
            }
            if node == end {
                let mut route = vec![b];
                let mut k = end;
                while k != start {
                    k = best[&k].1;
                    route.push(self.point(k));
                }
                route.reverse();
                return self.shorten(&route, budget);
            }
            budget.expanded += 1;
            let p = self.point(node);
            for i in 0..4 {
                for n in [node[i].wrapping_sub(1), node[i] + 1] {
                    if n >= dimensions[i] {
                        continue;
                    }
                    let mut next = node;
                    next[i] = n;
                    let q = self.point(next);
                    let g = cost + self.distance(p, q);
                    if best.get(&next).is_some_and(|v| v.0 <= g) || !self.free(p, q, budget)? {
                        continue;
                    }
                    best.insert(next, (g, node));
                    let h = self.distance(q, b);
                    open.push(Reverse(((g + h).to_bits(), g.to_bits(), next)));
                }
            }
        }
        Err("no swept-box path inside the allowed translation bounds".into())
    }

    // Try line-of-sight shortcuts only within a run of slides. Never turn
    // a checked pair of primitive moves into an unchecked screw motion.
    fn shorten(&self, path: &[Node], budget: &mut Budget) -> Result<Vec<Node>, String> {
        let mut out = vec![path[0]];
        let mut i = 0;
        while i + 1 < path.len() {
            let mut j = i + 1;
            if path[i].layer == path[j].layer {
                while j + 1 < path.len() && path[j + 1].layer == path[i].layer {
                    j += 1;
                }
                while j > i + 1 && !self.free(path[i], path[j], budget)? {
                    j -= 1;
                }
            }
            out.push(path[j]);
            i = j;
        }
        Ok(out)
    }
}
