//! Inspect the triangle surface, welding coincident seams within a part only.
mod analysis;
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
