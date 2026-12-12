//! Immutable triangle acceleration shared across the render workers.
mod build;
mod ray;
#[cfg(test)]
mod tests;

use super::{geometry::World, math::V};
use ray::Ray;

// Construction stops at this depth, so traversal can defer one sibling at
// each branch without allocating or recursing per ray.
const MAX_DEPTH: usize = 56;

#[derive(Clone, Copy)]
struct Bounds {
    lo: V,
    hi: V,
}

struct Node {
    bounds: Bounds,
    // An interior node stores its two children consecutively. A leaf indexes
    // a contiguous span of triangles in traversal order instead.
    start: u32,
    count: u32,
}

struct Triangle {
    vertices: [V; 3],
    index: u32,
}

pub(super) struct Bvh {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Hit {
    pub index: usize,
    pub t: f32,
    pub bary: [f32; 3],
}

impl Bvh {
    pub fn new(world: &World) -> Self {
        Self::build(world.tris.len(), |i| {
            world.tris[i].ids.map(|id| world.verts[id as usize].p)
        })
    }

    /// Closest intersection on either side, using the supplied ray's units.
    /// Both limits are inclusive. Equal hits prefer the earlier source triangle.
    pub fn hit(&self, origin: V, dir: V, min: f32, max: f32) -> Option<Hit> {
        self.trace::<false>(origin, dir, min, max)
    }

    /// Stop on the first geometric blocker. All surfaces count as opaque here.
    pub fn occluded(&self, origin: V, dir: V, min: f32, max: f32) -> bool {
        self.trace::<true>(origin, dir, min, max).is_some()
    }

    fn trace<const ANY: bool>(&self, origin: V, dir: V, min: f32, mut max: f32) -> Option<Hit> {
        let ray = Ray::new(origin, dir);
        if !ray.entry(self.nodes.first()?.bounds, min, max).is_finite() {
            return None;
        }
        let mut deferred = [(0, 0.); MAX_DEPTH];
        let mut len = 0;
        let mut current = 0;
        let mut best = None;
        'walk: loop {
            let node = &self.nodes[current];
            let start = node.start as usize;
            if node.count == 0 {
                let left = ray.entry(self.nodes[start].bounds, min, max);
                let right = ray.entry(self.nodes[start + 1].bounds, min, max);
                if left.is_finite() || right.is_finite() {
                    let offset = usize::from(right < left);
                    current = start + offset;
                    let farther = left.max(right);
                    if farther.is_finite() {
                        deferred[len] = (start + 1 - offset, farther);
                        len += 1;
                    }
                    continue;
                }
            } else {
                for tri in &self.triangles[start..start + node.count as usize] {
                    if let Some(hit) = ray.intersection(tri, min, max) {
                        if ANY {
                            return Some(hit);
                        }
                        if hit.t < max || best.is_none_or(|h: Hit| hit.index < h.index) {
                            best = Some(hit);
                            max = hit.t;
                        }
                    }
                }
            }
            while len > 0 {
                len -= 1;
                let (index, entry) = deferred[len];
                if entry <= max {
                    current = index;
                    continue 'walk;
                }
            }
            return best;
        }
    }
}
