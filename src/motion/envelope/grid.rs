//! Rasterize slabs into horizontal spans, without enumerating cells along X.
use super::{Bounds, V};
use crate::motion::transform::{add, cross, dot, len, scale, sub, unit, Frame};
use std::array::from_fn;

const WORLD: [V; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
const LIMIT: usize = 2_000_000;
pub(super) const BUDGET: &str =
    "motion envelope budget exceeded, increase cell size or select fewer parts";

pub(super) struct Pose {
    center: V,
    axes: [V; 3],
    extent: [V; 3],
}

impl Pose {
    pub fn at(frame: Frame, bounds: Bounds) -> Self {
        let axes = WORLD.map(|n| frame.vector(n));
        Self {
            center: frame.point(scale(add(bounds.lo, bounds.hi), 0.5)),
            extent: from_fn(|i| scale(axes[i], (bounds.hi[i] - bounds.lo[i]) * 0.5)),
            axes,
        }
    }
    fn project(&self, n: V) -> (f64, f64) {
        let c = dot(self.center, n);
        let r: f64 = self.extent.iter().map(|&e| dot(e, n).abs()).sum();
        (c - r, c + r)
    }
}

struct Slab {
    axis: V,
    low: f64,
    high: f64,
}

impl Slab {
    // Every corner's chord lies in the convex hull of the endpoint boxes.
    // Grow its projection by the curve error, margin and voxel half-width.
    fn new(a: &Pose, b: &Pose, axis: V, pad: f64, cell: f64) -> Self {
        let (l, h) = a.project(axis);
        let (m, k) = b.project(axis);
        let r = pad * len(axis) + 0.5 * cell * axis.iter().map(|v| v.abs()).sum::<f64>();
        Self {
            axis,
            low: l.min(m) - r,
            high: h.max(k) + r,
        }
    }

    fn clip(&self, y: f64, z: f64, lo: &mut f64, hi: &mut f64) -> bool {
        let [nx, ny, nz] = self.axis;
        let at = ny * y + nz * z;
        if nx == 0. {
            return self.low <= at && at <= self.high;
        }
        let u = (self.low - at) / nx;
        let v = (self.high - at) / nx;
        *lo = lo.max(u.min(v));
        *hi = hi.min(u.max(v));
        *lo <= *hi
    }
}

pub(super) struct Grid {
    pub cell: f64,
    // [y,z,x inclusive,x exclusive]
    pub rows: Vec<[i32; 4]>,
    tested: usize,
}

impl Grid {
    pub fn new(cell: f64) -> Self {
        Self {
            cell,
            rows: Vec::new(),
            tested: 0,
        }
    }

    pub fn cover(&mut self, a: &Pose, b: &Pose, pad: f64) -> Result<(), String> {
        let cell = self.cell;
        let world = WORLD.map(|n| Slab::new(a, b, n, pad, cell));
        let mut bounds = [[0; 2]; 3];
        for (i, p) in world.iter().enumerate() {
            let ticks = [p.low / cell - 0.5, p.high / cell - 0.5];
            if ticks.iter().any(|n| !(-1e6..=1e6).contains(n)) {
                return Err("keep grid coordinates within one million cells of the origin".into());
            }
            bounds[i] = [ticks[0].ceil() as i32, ticks[1].floor() as i32];
        }
        let [_, [y0, y1], [z0, z1]] = bounds;
        let count = (y1 - y0 + 1) as usize;
        self.tested += count.saturating_mul((z1 - z0 + 1) as usize).min(LIMIT + 1);
        if self.tested > LIMIT {
            return Err(BUDGET.into());
        }

        // Either box's face normals, edge cross axes and normals along
        // the sweep may reject a row. Missing a plane only adds volume.
        let travel = sub(b.center, a.center);
        let mut planes = Vec::new();
        for n in a.axes.into_iter().chain(b.axes) {
            planes.push(Slab::new(a, b, n, pad, cell));
            for edge in WORLD.into_iter().chain([travel]) {
                if let Some(axis) = unit(cross(n, edge)) {
                    planes.push(Slab::new(a, b, axis, pad, cell));
                }
            }
        }
        for n in WORLD {
            if let Some(axis) = unit(cross(n, travel)) {
                planes.push(Slab::new(a, b, axis, pad, cell));
            }
        }
        for y in y0..=y1 {
            for z in z0..=z1 {
                let mid = |i: i32| (f64::from(i) + 0.5) * cell;
                let (mut lo, mut hi) = (world[0].low, world[0].high);
                if planes
                    .iter()
                    .all(|s| s.clip(mid(y), mid(z), &mut lo, &mut hi))
                {
                    let start = (lo / cell - 0.5).ceil() as i32;
                    let end = (hi / cell - 0.5).floor() as i32;
                    if start <= end {
                        self.rows.push([y, z, start, end + 1]);
                    }
                }
            }
        }
        Ok(())
    }
}
