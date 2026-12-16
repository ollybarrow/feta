//! Retriangulate by contracting vertex fans against original surface quadrics.
mod quadric;
#[cfg(test)]
mod tests;
mod topology;

use crate::model::Mesh;
use quadric::{cost, dot, sub, Point, Quadric};

#[derive(Clone, Copy)]
struct Edge(usize, usize);
type Fan = Vec<Edge>;

fn connect(indices: &[u32], fan: &mut [Fan]) {
    fan.iter_mut().for_each(Vec::clear);
    for t in indices.as_chunks::<3>().0 {
        let [x, y, z] = t.map(|i| i as usize);
        fan[x].push(Edge(y, z));
        fan[y].push(Edge(z, x));
        fan[z].push(Edge(x, y));
    }
}

struct Surface {
    points: Vec<Point>,
    fan: Vec<Fan>,
    mate: Vec<usize>,
    q: Vec<Quadric>,
}

impl Surface {
    fn new(mesh: &Mesh) -> Self {
        let points: Vec<_> = mesh.positions.iter().map(|p| p.map(f64::from)).collect();
        let mut fan = vec![Fan::new(); points.len()];
        connect(&mesh.indices, &mut fan);
        let q = Quadric::build(&points, &fan);
        Self {
            points,
            fan,
            mate: topology::seams(mesh),
            q,
        }
    }

    fn best(&self, m: &Mesh, i: usize, tol: f64) -> Option<(f64, usize, usize, bool)> {
        let peer = self.mate[i];
        if peer == usize::MAX || peer < i {
            return None;
        }
        let row = &self.fan[i];
        let edge = topology::boundary(row)?;
        if peer != i && (edge.is_none() || topology::boundary(&self.fan[peer])?.is_none()) {
            return None;
        }
        if let Some(Edge(a, b)) = edge {
            let p = self.points[i];
            let [u, v] = [a, b].map(|j| sub(self.points[j], p));
            // Do not cut across a pronounced corner of an open patch.
            if dot(u, v) >= 0. {
                return None;
            }
        }
        let mut best = tol;
        let mut choice = None;
        let mut consider = |j: usize| {
            let d = self.q[i].error(self.points[j]);
            if d >= best {
                return;
            }
            let delta = sub(self.points[j], self.points[i]);
            let mut score = d + cost(m, i, j, delta, tol);
            if peer != i {
                let other = self.mate[j];
                if other == j || other == usize::MAX || peer == j || other == i {
                    return;
                }
                score = score
                    .max(self.q[peer].error(self.points[other]) + cost(m, peer, other, delta, tol));
                if score >= best
                    || !topology::allowed(m, &self.points, &self.fan, peer, other, true)
                {
                    return;
                }
            }
            if score < best && topology::allowed(m, &self.points, &self.fan, i, j, edge.is_some()) {
                best = score;
                choice = Some((score, i, j, edge.is_some()));
            }
        };
        if let Some(Edge(a, b)) = edge {
            consider(a);
            consider(b);
        } else {
            for e in row {
                consider(e.0);
            }
        }
        choice
    }

    fn pass(&mut self, m: &mut Mesh, target: usize, tol: f64) -> bool {
        let mut candidates: Vec<_> = (0..self.points.len())
            .filter_map(|i| self.best(m, i, tol))
            .collect();
        candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut pinned = vec![false; self.points.len()];
        let mut remap: Vec<_> = (0..self.points.len() as u32).collect();
        let mut count = m.indices.len() / 3;
        for (_, i, j, border) in candidates {
            if count <= target {
                break;
            }
            let paired = self.mate[i] != i;
            let edges = [(i, j), (self.mate[i], self.mate[j])];
            let active = &edges[..1 + usize::from(paired)];
            if active.iter().any(|&(u, v)| pinned[u] || pinned[v]) {
                continue;
            }
            for &(i, j) in active {
                for &Edge(x, y) in &self.fan[i] {
                    pinned[x] = true;
                    pinned[y] = true;
                }
                pinned[i] = true;
                remap[i] = j as u32;
                let old = self.q[i];
                self.q[j].add(old);
                count -= if border { 1 } else { 2 };
            }
        }
        if count == m.indices.len() / 3 {
            return false;
        }
        let mut out = Vec::with_capacity(3 * count);
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| remap[i as usize]);
            if a != b && b != c && c != a {
                out.extend([a, b, c]);
            }
        }
        m.indices = out;
        true
    }
}

fn compact<T: Copy>(data: &mut Vec<T>, order: &[usize]) {
    if !data.is_empty() {
        *data = order.iter().map(|&i| data[i]).collect();
    }
}

pub(super) fn reduce(mesh: &mut Mesh, target: usize, error: f32) {
    if target >= mesh.indices.len() / 3 || error <= 0. || !error.is_finite() {
        return;
    }
    let mut s = Surface::new(mesh);
    let before = mesh.indices.len();
    for _ in 0..40 {
        if !s.pass(mesh, target, f64::from(error).powi(2)) || mesh.indices.len() / 3 <= target {
            break;
        }
        connect(&mesh.indices, &mut s.fan);
    }
    if before == mesh.indices.len() {
        return;
    }
    let mut order = Vec::new();
    let mut ids = vec![u32::MAX; mesh.positions.len()];
    for v in &mut mesh.indices {
        let slot = &mut ids[*v as usize];
        if *slot == u32::MAX {
            *slot = order.len() as u32;
            order.push(*v as usize);
        }
        *v = *slot;
    }
    compact(&mut mesh.positions, &order);
    compact(&mut mesh.normals, &order);
    compact(&mut mesh.texcoords, &order);
    compact(&mut mesh.tangents, &order);
    compact(&mut mesh.colors, &order);
}
