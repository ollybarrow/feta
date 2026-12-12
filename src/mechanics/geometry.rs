//! Measure in a frame attached to each wheel. Lengths are fractions of its radius.
use super::rolling::{axes, Wheel};
pub(super) use crate::model::math::{add, cross, dot, scale, sub, unit, V};
use crate::model::Mesh;

pub fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}
pub fn bounds(m: &Mesh, axis: V) -> (f64, f64) {
    m.positions
        .iter()
        .map(|p| dot(p.map(f64::from), axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        })
}

#[derive(Clone, Copy)]
pub struct Frame {
    pub origin: V,
    pub x: V,
    pub up: V,
    pub inward: V,
    pub r: f64,
}
impl Frame {
    pub fn new(w: &Wheel, other: &Wheel) -> Option<Self> {
        let x = w.axis;
        let mut up = unit(cross(x, sub(other.center, w.center)))?;
        if up[1] < 0. {
            up = scale(up, -1.);
        }
        if up[1] < 0.65 {
            return None;
        }
        let mut inward = cross(up, x);
        if dot(inward, sub(other.center, w.center)) < 0. {
            inward = scale(inward, -1.);
        }
        Some(Self {
            origin: w.center,
            x,
            up,
            inward,
            r: w.radius,
        })
    }
    pub fn dir(self, v: V) -> V {
        [self.x, self.up, self.inward].map(|a| dot(a, v))
    }
    pub fn world(self, [x, y, z]: V) -> V {
        add(
            self.origin,
            scale(
                add(
                    scale(self.x, x),
                    add(scale(self.up, y), scale(self.inward, z)),
                ),
                self.r,
            ),
        )
    }
    pub fn describe(self, ms: &[Mesh]) -> Vec<Part> {
        ms.iter()
            .enumerate()
            .map(|(i, m)| {
                let intervals = [self.x, self.up, self.inward].map(|a| {
                    let (a0, a1) = bounds(m, a);
                    (
                        (0.5 * (a0 + a1) - dot(self.origin, a)) / self.r,
                        (a1 - a0) / self.r,
                    )
                });
                let center = intervals.map(|s| s.0);
                let size = intervals.map(|s| s.1);
                let basis = axes(&m.positions);
                let mut line = self.dir(basis[0]);
                if line[1] < 0. {
                    line = scale(line, -1.);
                }
                let spans = basis.map(|a| {
                    let (lo, hi) = bounds(m, a);
                    (hi - lo) / self.r
                });
                let radial = m
                    .positions
                    .iter()
                    .map(|p| {
                        let [_, y, z] = self.dir(sub(p.map(f64::from), self.origin));
                        y.hypot(z) / self.r
                    })
                    .fold((f64::INFINITY, 0f64), |(a, b), r| (a.min(r), b.max(r)));
                Part {
                    i,
                    center,
                    size,
                    line,
                    len: spans[0],
                    thickness: spans[1].max(spans[2]),
                    radial,
                }
            })
            .collect()
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub i: usize,
    pub center: V,
    pub size: V,
    pub line: V,
    pub len: f64,
    pub thickness: f64,
    pub radial: (f64, f64),
}
impl Part {
    pub fn side(&self) -> f64 {
        self.center[0].abs()
    }
    pub fn extent(&self) -> f64 {
        self.size.into_iter().fold(0., f64::max)
    }
    pub fn guard(&self) -> bool {
        self.radial.0 > 1.005
            && self.radial.1 < 1.42
            && self.center[1] > 0.55
            && self.side() < 0.27
            && self.size[0] < 0.57
            && self.size[2] > 0.6
    }
    pub fn companion(&self, parts: &[Self]) -> Option<usize> {
        let [x, y, z] = self.center;
        parts
            .iter()
            .find(|b| {
                b.i != self.i
                    && length(sub([-x, y, z], b.center)) < 0.055
                    && length(sub(self.size, b.size)) < 0.09
                    && dot(self.line, b.line).abs() > 0.98
            })
            .map(|b| b.i)
    }
    pub fn in_hub(&self) -> bool {
        self.radial.1 < 0.355 && self.side() < 0.48 && self.size[0] < 1.1
    }
}
