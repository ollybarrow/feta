//! Inspect the triangle surface, welding coincident seams within a part only.
use crate::model::{
    math::{cross, dot, sub, V},
    Mesh, Sets,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub(crate) type Face = [u32; 3];

pub(crate) struct Geometry {
    pub points: Vec<V>,
    pub faces: Vec<Face>,
    // Map each input vertex to a welded vertex, retaining the input order.
    pub weld: Vec<u32>,
}

#[derive(Default, Serialize)]
pub(crate) struct Stats {
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub non_manifold_vertices: usize,
    pub duplicate_faces: usize,
    pub inconsistent_edges: usize,
    pub inverted_shells: usize,
    pub zero_volume_shells: usize,
    pub non_orientable_components: usize,
    pub components: usize,
}

pub(crate) struct Analysis {
    pub stats: Stats,
    pub flip: Vec<bool>,
    pub boundary: Vec<[u32; 2]>,
}

impl Stats {
    pub fn manifold(&self) -> bool {
        self.non_manifold_edges == 0 && self.non_manifold_vertices == 0 && self.duplicate_faces == 0
    }
    pub fn watertight(&self) -> bool {
        self.manifold() && self.boundary_edges == 0
    }
    pub fn oriented(&self) -> bool {
        self.inverted_shells == 0
            && self.non_orientable_components == 0
            && self.inconsistent_edges == 0
    }
}

pub(super) fn key(mut f: Face) -> Face {
    f.sort_unstable();
    f
}

const OPEN: u32 = u32::MAX;
const MANY: u32 = OPEN - 1;

fn next(i: usize) -> usize {
    if i % 3 == 2 {
        i - 2
    } else {
        i + 1
    }
}

impl Geometry {
    pub fn new(mesh: &Mesh) -> Self {
        let mut points = Vec::new();
        let mut ids = HashMap::new();
        let weld: Vec<_> = mesh
            .positions
            .iter()
            .map(|p| {
                let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
                *ids.entry(key).or_insert_with(|| {
                    points.push(p.map(f64::from));
                    (points.len() - 1) as u32
                })
            })
            .collect();
        let faces = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|f| f.map(|i| weld[i as usize]))
            .collect();
        Self {
            points,
            faces,
            weld,
        }
    }

    pub fn vertices(&self, face: Face) -> [V; 3] {
        face.map(|i| self.points[i as usize])
    }

    pub fn analyze(&self) -> Analysis {
        let mut stats = Stats::default();
        let mut seen = HashSet::new();
        for &face in &self.faces {
            if !seen.insert(key(face)) {
                stats.duplicate_faces += 1;
            }
        }
        drop(seen);
        // Index directed half edges by the offset of their first corner.
        let corners = self.faces.as_flattened();
        let mut pair = vec![OPEN; corners.len()];
        let mut edges = HashMap::new();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[next(i)];
            let first = *edges.entry((a.min(b), a.max(b))).or_insert(i);
            if i == first {
                continue;
            }
            match pair[first] {
                OPEN => {
                    pair[first] = i as u32;
                    pair[i] = first as u32;
                }
                previous => {
                    if previous != MANY {
                        stats.non_manifold_edges += 1;
                        pair[previous as usize] = MANY;
                    }
                    pair[first] = MANY;
                    pair[i] = MANY;
                }
            }
        }
        drop(edges);

        // Two otherwise closed surfaces can pinch at a single vertex. All
        // incident face corners must belong to one connected fan.
        let mut fans = Sets::new(corners.len());
        let mut bad = vec![false; self.points.len()];
        for (i, &other) in pair.iter().enumerate() {
            if other == MANY {
                bad[corners[i] as usize] = true;
                bad[corners[next(i)] as usize] = true;
            } else if other == OPEN {
                stats.boundary_edges += 1;
            } else if i < other as usize {
                let j = other as usize;
                let (p, q) = if corners[i] == corners[j] {
                    stats.inconsistent_edges += 1;
                    (j, next(j))
                } else {
                    (next(j), j)
                };
                fans.join(i as u32, p as u32);
                fans.join(next(i) as u32, q as u32);
            }
        }
        let mut roots = vec![OPEN; self.points.len()];
        for (i, &v) in corners.iter().enumerate() {
            let r = fans.root(i as u32);
            let vertex = v as usize;
            if roots[vertex] != OPEN && roots[vertex] != r {
                bad[vertex] = true;
            }
            roots[vertex] = r;
        }
        stats.non_manifold_vertices = bad.into_iter().filter(|&b| b).count();
        drop(fans);
        drop(roots);

        let mut visited = vec![false; self.faces.len()];
        let mut flip = visited.clone();
        let mut component = Vec::new();
        let mut boundary = Vec::new();
        for (seed, face) in self.faces.iter().enumerate() {
            if visited[seed] {
                continue;
            }
            stats.components += 1;
            let mut orientable = true;
            let mut closed = true;
            let mut volume6 = 0.;
            let origin = self.points[face[0] as usize];
            component.clear();
            component.push(seed);
            visited[seed] = true;
            let mut cursor = 0;
            while cursor < component.len() {
                let i = component[cursor];
                cursor += 1;
                let [a, b, c] = self.vertices(self.faces[i]).map(|p| sub(p, origin));
                let v = dot(a, cross(b, c));
                volume6 += if flip[i] { -v } else { v };
                for e in 3 * i..3 * i + 3 {
                    let j = pair[e];
                    if j == OPEN || j == MANY {
                        closed = false;
                        if j == OPEN {
                            let u = corners[e];
                            let v = corners[next(e)];
                            // Reversed edge for the potential cap.
                            boundary.push(if flip[i] { [u, v] } else { [v, u] });
                        }
                        continue;
                    }
                    let f = j as usize / 3;
                    let reversed = flip[i] ^ (corners[e] == corners[j as usize]);
                    if visited[f] {
                        orientable &= flip[f] == reversed;
                    } else {
                        visited[f] = true;
                        flip[f] = reversed;
                        component.push(f);
                    }
                }
            }
            if !orientable {
                stats.non_orientable_components += 1;
            } else if closed && volume6 == 0. {
                stats.zero_volume_shells += 1;
            } else if closed && volume6 < 0. {
                stats.inverted_shells += 1;
                for &i in &component {
                    flip[i] = !flip[i];
                }
            }
        }
        Analysis {
            stats,
            flip,
            boundary,
        }
    }

    pub fn orient(&mut self, analysis: &Analysis) -> usize {
        let mut count = 0;
        for (face, &reversed) in self.faces.iter_mut().zip(&analysis.flip) {
            if reversed {
                face.swap(1, 2);
                count += 1;
            }
        }
        count
    }
}
