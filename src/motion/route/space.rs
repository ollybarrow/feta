//! The reference point is a translation, not the centre of the moving assembly.
//! Every pair contributes its own forbidden offsets, preserving gaps between parts.
use super::V;
use crate::model::Mesh;
use std::array::from_fn;

#[derive(Clone, Copy)]
pub(in crate::motion) struct Bounds {
    pub lo: V,
    pub hi: V,
}

impl Bounds {
    pub fn mesh(mesh: &Mesh) -> Result<Self, String> {
        let mut bounds = Self {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        for p in &mesh.positions {
            bounds.include(p.map(f64::from));
        }
        if !bounds.lo[0].is_finite() {
            return Err(format!("empty mesh {:?}", mesh.name));
        }
        Ok(bounds)
    }

    pub fn include(&mut self, point: V) {
        self.lo = from_fn(|i| self.lo[i].min(point[i]));
        self.hi = from_fn(|i| self.hi[i].max(point[i]));
    }

    pub fn magnitude(self) -> f64 {
        self.lo
            .into_iter()
            .chain(self.hi)
            .map(f64::abs)
            .fold(0., f64::max)
    }

    pub fn contains(self, p: V) -> bool {
        (0..3).all(|i| self.lo[i] <= p[i] && p[i] <= self.hi[i])
    }

    // Minkowski sum of the fixed box and the reflected moving box.
    pub fn forbidden(self, moving: Self, gap: f64) -> Self {
        Self {
            lo: from_fn(|i| self.lo[i] - moving.hi[i] - gap),
            hi: from_fn(|i| self.hi[i] - moving.lo[i] + gap),
        }
    }

    // Intersect the three closed slab intervals with the entire segment.
    // A parallel segment on a face, or an isolated corner touch, also blocks.
    pub fn entry(self, a: V, b: V) -> Option<f64> {
        let (mut near, mut far) = (0_f64, 1_f64);
        for i in 0..3 {
            let delta = b[i] - a[i];
            if delta == 0. {
                if a[i] < self.lo[i] || a[i] > self.hi[i] {
                    return None;
                }
            } else {
                let u = (self.lo[i] - a[i]) / delta;
                let v = (self.hi[i] - a[i]) / delta;
                near = near.max(u.min(v));
                far = far.min(u.max(v));
                if near > far {
                    return None;
                }
            }
        }
        Some(near)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Wall<'a> {
    pub moving: &'a str,
    pub fixed: &'a str,
    pub bounds: Bounds,
}

pub(super) struct Budget {
    pub probes: usize,
    pub expanded: usize,
}

impl Budget {
    pub fn probe(&mut self, count: usize) -> Result<(), String> {
        self.probes += count;
        if self.probes > 12_000_000 || self.expanded > 100_000 {
            Err("route search budget exceeded, narrow the selections or add waypoints".into())
        } else {
            Ok(())
        }
    }

    pub fn first(&mut self, walls: &[Wall], a: V, b: V) -> Result<Option<usize>, String> {
        self.probe(walls.len())?;
        Ok(walls
            .iter()
            .enumerate()
            .filter_map(|(i, w)| w.bounds.entry(a, b).map(|t| (i, t)))
            .min_by(|(_, x), (_, y)| x.total_cmp(y))
            .map(|p| p.0))
    }
}
