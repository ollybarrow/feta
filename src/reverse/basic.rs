use crate::model::{math::*, Mesh, Shape};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub center: V,
    pub size: V,
    pub span: f64,
}

impl Bounds {
    pub fn new(m: &Mesh) -> Self {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &m.positions {
            for j in 0..3 {
                lo[j] = lo[j].min(f64::from(p[j]));
                hi[j] = hi[j].max(f64::from(p[j]));
            }
        }
        let size = sub(hi, lo);
        Self {
            center: scale(add(lo, hi), 0.5),
            span: size.into_iter().fold(0., f64::max),
            size,
        }
    }
    pub fn block(&self, m: &Mesh) -> Option<Shape> {
        if self.size.contains(&0.) || m.indices.len() < 36 {
            return None;
        }
        let on_face = |p: &[f32; 3]| {
            (0..3).any(|j| {
                ((f64::from(p[j]) - self.center[j]).abs() - self.size[j] * 0.5).abs()
                    < self.span * 1e-5
            })
        };
        m.positions.iter().all(on_face).then_some(Shape::Box {
            center: self.center,
            size: self.size,
        })
    }
    pub fn ellipse(&self, m: &Mesh) -> Option<Shape> {
        let sides = m.indices.len() / 6;
        let segments = (4usize..=256).find(|&n| n * (n.div_ceil(2) - 1) == sides)?;
        let step = std::f64::consts::TAU / segments as f64;
        let overlap = if segments.div_ceil(2) % 2 == 0 {
            1.
        } else {
            (std::f64::consts::FRAC_PI_2 / segments.div_ceil(2) as f64).cos()
        };
        let mut center = self.center;
        let mut radii = scale(self.size, 0.5);
        for k in [0, 2] {
            let coord = |i: usize| {
                if k == 0 {
                    (i as f64 * step).cos()
                } else {
                    -(i as f64 * step).sin()
                }
            };
            let max = (0..segments).map(coord).fold(f64::NEG_INFINITY, f64::max) * overlap;
            let min = (0..segments).map(coord).fold(f64::INFINITY, f64::min) * overlap;
            radii[k] = self.size[k] / (max - min);
            center[k] -= radii[k] * (max + min) * 0.5;
        }
        if radii.contains(&0.) {
            return None;
        }
        for p in &m.positions {
            let local = sub(p.map(f64::from), center);
            let norm: f64 = (0..3).map(|j| (local[j] / radii[j]).powi(2)).sum();
            if (norm - 1.).abs() > 0.02 {
                return None;
            }
        }
        Some(Shape::Ellipsoid {
            center,
            radii,
            segments: Some(segments),
        })
    }
}
