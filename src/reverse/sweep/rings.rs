//! Recover ordered cross sections from a pair of cap fans and their triangle
//! strips. A position weld joins hard cap seams without relying on vertex order.
use crate::model::{math::*, Mesh};
use std::collections::HashMap;

pub(super) struct Hull {
    pub(super) vertices: Vec<V>,
    // For each directed edge (a,b) store opposite vertex c of triangle (a,b,c).
    pub(super) faces: Vec<Vec<(usize, usize)>>,
}

impl Hull {
    pub(super) fn read(m: &Mesh, weld_seams: bool) -> Option<Self> {
        let count = m.indices.len() / 6;
        if weld_seams
            && (!(6..=256 * 1024).contains(&count)
                || !m.indices.len().is_multiple_of(6)
                || m.positions.len() < count + 2)
        {
            return None;
        }
        let mut weld = HashMap::with_capacity(if weld_seams { count + 2 } else { 0 });
        let mut vertices = if weld_seams {
            Vec::with_capacity(count + 2)
        } else {
            m.positions.iter().map(|p| p.map(f64::from)).collect()
        };
        let mut faces = vec![
            vec![];
            if weld_seams {
                count + 2
            } else {
                vertices.len()
            }
        ];
        for triangle in m.indices.chunks_exact(3) {
            let mut ids = [0; 3];
            for (i, &index) in triangle.iter().enumerate() {
                let p = *m.positions.get(index as usize)?;
                if !weld_seams {
                    ids[i] = index as usize;
                    continue;
                }
                let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
                ids[i] = *weld.entry(key).or_insert_with(|| {
                    vertices.push(p.map(f64::from));
                    vertices.len() - 1
                });
            }
            let [a, b, c] = ids;
            for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
                let list = faces.get_mut(i)?;
                if i == j || list.len() == 256 || list.iter().any(|&(v, _)| v == j) {
                    return None;
                }
                list.push((j, k));
            }
        }
        (vertices.len() == faces.len()).then_some(Self { vertices, faces })
    }
    pub(super) fn third(&self, a: usize, b: usize) -> Option<usize> {
        self.faces[a]
            .iter()
            .find_map(|&(v, w)| (v == b).then_some(w))
    }
    // A fitted section has a central fan on each cap. This rejects domes
    // and distinguishes real cap fans from other degree-five vertices.
    // Leave room for a centre and perimeter rounded to a coarse grid.
    fn centered(&self, i: usize) -> bool {
        let mut sum = [0.; 3];
        let mut largest: f64 = 0.;
        for &(j, _) in &self.faces[i] {
            let offset = sub(self.vertices[j], self.vertices[i]);
            sum = add(sum, offset);
            largest = largest.max(dot(offset, offset));
        }
        dot(sum, sum) <= largest * (self.faces[i].len() as f64 * 0.18).powi(2)
    }
    fn strip(&self, cap: usize) -> Option<Vec<Vec<V>>> {
        let n = self.faces[cap].len();
        let n_rings = (self.vertices.len() - 2) / n;
        if !(2..=1024).contains(&n_rings) {
            return None;
        }
        let mut row = vec![self.faces[cap][0].0];
        for j in 1..n {
            row.push(self.third(row[j - 1], cap)?);
        }
        if self.third(row[n - 1], cap)? != row[0] {
            return None;
        }
        self.trace(row, n_rings, Some(cap))
    }
    pub(super) fn trace(
        &self,
        mut row: Vec<usize>,
        n_rings: usize,
        cap: Option<usize>,
    ) -> Option<Vec<Vec<V>>> {
        let mut seen = vec![false; self.vertices.len()];
        let n = row.len();
        if let Some(v) = cap {
            seen[v] = true;
        }
        let mut layers = Vec::with_capacity(n_rings);
        for i in 0..n_rings {
            let mut ring = Vec::with_capacity(n);
            let mut next = vec![0; n];
            for (j, &a) in row.iter().enumerate() {
                if std::mem::replace(&mut seen[a], true) {
                    return None;
                }
                ring.push(self.vertices[a]);
                let k = (j + 1) % n;
                if cap.is_none() && i + 1 == n_rings {
                    if self.third(a, row[k]).is_some() {
                        return None;
                    }
                } else {
                    next[k] = self.third(a, row[k])?;
                }
            }
            layers.push(ring);
            if i + 1 == n_rings {
                if cap.is_some()
                    && (seen[next[0]]
                        || !self.centered(next[0])
                        || next.iter().any(|&v| v != next[0]))
                {
                    return None;
                }
            } else {
                for (j, &a) in row.iter().enumerate() {
                    if self.third(a, next[(j + 1) % n])? != next[j] {
                        return None;
                    }
                }
            }
            row = next;
        }
        Some(layers)
    }
}

pub(super) fn sections(m: &Mesh) -> Option<Vec<Vec<V>>> {
    let hull = Hull::read(m, true)?;
    // Every vertex except the two cap centres has either five (end)
    // or six (interior) neighbours, even if the profile twists.
    let rims = hull.faces.iter().filter(|f| f.len() == 5).count();
    let count = hull.vertices.len() - 2;
    let mut caps: Vec<_> = hull
        .faces
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let n = f.len();
            ((3..=256).contains(&n)
                && count.is_multiple_of(n)
                && rims == 2 * n + 2 * usize::from(n == 5)
                && f.iter().all(|&(j, _)| hull.faces[j].len() == 5)
                && hull.centered(i))
            .then_some(i)
        })
        .collect();
    // A two-ring pentagonal prism can have 12 apparent fan centres.
    if caps.len() > 12 {
        return None;
    }
    caps.sort_unstable_by(|&a, &b| {
        hull.vertices[a]
            .partial_cmp(&hull.vertices[b])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    caps.into_iter().find_map(|cap| {
        // A smooth turned pole can also look like a flat cap. Its angular
        // seam splits the centre while the perimeter shares wall normals.
        let p = hull.vertices[cap].map(|x| x as f32);
        let n = hull.faces[cap].len();
        if m.positions.len() == count + count / n + 2 * n
            && m.positions.iter().filter(|&&q| q == p).count() == n
        {
            return None;
        }
        hull.strip(cap)
    })
}
