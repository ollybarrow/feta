//! Sparse A* on the faces of encountered obstacles. Every proposed shortcut
//! is rechecked against the entire scene before the path is accepted.
use super::space::{Bounds, Budget, Wall};
use super::V;
use std::{
    array::from_fn,
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

type Index = [usize; 3];

struct Grid<'a> {
    axes: [Vec<f64>; 3],
    walls: &'a [Bounds],
}
impl Grid<'_> {
    fn point(&self, node: Index) -> V {
        from_fn(|i| self.axes[i][node[i]])
    }
    fn index(&self, point: V) -> Index {
        from_fn(|i| self.axes[i].partition_point(|&n| n < point[i]))
    }
    fn free(&self, a: V, b: V, budget: &mut Budget) -> Result<bool, String> {
        budget.probe(self.walls.len())?;
        Ok(!self.walls.iter().any(|w| w.entry(a, b).is_some()))
    }
    fn solve(&self, a: V, b: V, budget: &mut Budget) -> Result<Vec<V>, String> {
        let start = self.index(a);
        let end = self.index(b);
        let mut best = HashMap::from([(start, (0_f64, start))]);
        // All costs are finite and nonnegative, so their bits sort numerically.
        let mut open = BinaryHeap::from([Reverse((0u64, 0u64, start))]);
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
            for i in 0..3 {
                for n in [node[i].wrapping_sub(1), node[i] + 1] {
                    if n >= self.axes[i].len() {
                        continue;
                    }
                    let mut next = node;
                    next[i] = n;
                    let q = self.point(next);
                    let g = cost + (q[i] - p[i]).abs();
                    if best.get(&next).is_some_and(|v| v.0 <= g) || !self.free(p, q, budget)? {
                        continue;
                    }
                    best.insert(next, (g, node));
                    let h = (0..3).map(|k| (q[k] - b[k]).abs()).sum::<f64>();
                    open.push(Reverse(((g + h).to_bits(), g.to_bits(), next)));
                }
            }
        }
        Err("no swept-box path inside the allowed translation bounds".into())
    }

    fn shorten(&self, path: &[V], budget: &mut Budget) -> Result<Vec<V>, String> {
        let mut out = vec![path[0]];
        let mut i = 0;
        while i + 1 < path.len() {
            let mut j = path.len() - 1;
            while j > i + 1 && !self.free(path[i], path[j], budget)? {
                j -= 1;
            }
            out.push(path[j]);
            i = j;
        }
        Ok(out)
    }
}

pub(super) fn leg(
    a: V,
    b: V,
    limits: Bounds,
    walls: &[Wall],
    pad: f64,
    budget: &mut Budget,
) -> Result<Vec<V>, String> {
    let mut path = vec![a, b];
    let mut active = Vec::new();
    loop {
        let mut block = None;
        for edge in path.windows(2) {
            if let Some(i) = budget.first(walls, edge[0], edge[1])? {
                block = Some(walls[i]);
                break;
            }
        }
        let Some(hit) = block else {
            return Ok(path);
        };
        if active.len() >= 128 {
            return Err("too many route obstacles, add waypoints or narrow the selections".into());
        }
        active.push(hit.bounds);
        let axes = from_fn(|i| {
            let mut axis = vec![a[i], b[i]];
            for w in &active {
                let step = pad.max(w.magnitude() * 16. * f64::EPSILON);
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
            walls: &active,
        }
        .solve(a, b, budget)
        .map_err(|why| format!("{why} (blocked by {:?} and {:?})", hit.moving, hit.fixed))?;
    }
}
