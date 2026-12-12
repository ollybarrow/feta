//! A belt or chain is evidence of a drive only if it follows both sprockets
//! and both tangent runs. Its material and flexibility are not inferred.
use super::{Drive, Gear, Mesh};
use crate::model::math::{cross, dot, scale, sub, unit, V};

struct Path {
    origin: V,
    axis: V,
    x: V,
    y: V,
    distance: f64,
    near: f64,
    far: f64,
    depth: f64,
    half_width: f64,
}
impl Path {
    fn matches(&self, mesh: &Mesh) -> bool {
        if mesh.positions.len() < 16 {
            return false;
        }
        let d = self.distance;
        // Common external tangent normal for the half-plane y >= 0.
        let nx = (self.near - self.far) / d;
        let ny = (1. - nx * nx).sqrt();
        let mut wraps = [false; 6];
        let mut runs = [false; 6];
        let mut closest = [f64::INFINITY; 2];
        let mut z_min = f64::INFINITY;
        let mut z_max = f64::NEG_INFINITY;
        let mut profile = Vec::new();
        for p in &mesh.positions {
            let r = sub(p.map(f64::from), self.origin);
            let (x, y, z) = (dot(r, self.x), dot(r, self.y), dot(r, self.axis));
            if z.abs() > 2. * self.half_width + self.depth {
                return false;
            }
            z_min = z_min.min(z);
            z_max = z_max.max(z);
            let along = x * ny - y.abs() * nx;
            let gap = if along < 0. || along > d * ny {
                let end = usize::from(along > 0.);
                let (out, radius) = if end == 0 {
                    (-x, self.near)
                } else {
                    (x - d, self.far)
                };
                let radial = out.hypot(y);
                let error = (radial - radius) / self.depth;
                closest[end] = closest[end].min(error.abs());
                if out >= 0.8 * radial {
                    wraps[3 * end] = true;
                }
                if out > 0.3 * radial && y.abs() > 0.5 * radial {
                    wraps[3 * end + 1 + usize::from(y > 0.)] = true;
                }
                error
            } else {
                (nx * x + ny * y.abs() - self.near) / self.depth
            };
            if !(-1.15..=0.8).contains(&gap) {
                return false;
            }
            profile.push([along / (d * ny), y]);
        }
        if !wraps.iter().all(|b| *b)
            || closest.iter().any(|&x| x > 0.45)
            || z_min > self.half_width
            || z_max < -self.half_width
        {
            return false;
        }
        // A straight, sparsely tessellated run may have no intermediate
        // vertices. Require geometry crossing three sections of each run.
        for ids in mesh.indices.chunks_exact(3) {
            for i in 0..3 {
                let Some(&[a, y]) = profile.get(ids[i] as usize) else {
                    return false;
                };
                let Some(&[b, z]) = profile.get(ids[(i + 1) % 3] as usize) else {
                    return false;
                };
                if y * z <= 0. {
                    continue;
                }
                for (k, s) in [0.25, 0.5, 0.75].into_iter().enumerate() {
                    if a.min(b) <= s && a.max(b) >= s {
                        runs[k + 3 * usize::from(y > 0.)] = true;
                    }
                }
            }
        }
        runs.iter().all(|b| *b)
    }
}

pub(super) fn fit(a: &Gear, b: &Gear, axis: V, d: f64, meshes: &[Mesh]) -> Option<Drive> {
    let estimate = |g: &Gear| (g.root + g.tip) / (2. * g.teeth as f64);
    let scale_a = estimate(a);
    let scale_b = estimate(b);
    let pitch = (scale_a + scale_b) * 0.5;
    if (scale_a - scale_b).abs() > 0.08 * pitch {
        return None;
    }
    let offset = sub(b.center, a.center);
    let x = unit(sub(offset, scale(axis, dot(offset, axis))))?;
    let path = Path {
        origin: a.center,
        axis,
        x,
        y: cross(axis, x),
        distance: d,
        near: a.tip,
        far: b.tip,
        depth: (a.tip - a.root).min(b.tip - b.root),
        half_width: 0.5 * a.width.max(b.width),
    };
    let carrier = meshes
        .iter()
        .enumerate()
        .filter_map(|(i, m)| (i != a.index && i != b.index && path.matches(m)).then_some(i))
        .collect::<Vec<_>>();
    if carrier.is_empty() {
        return None;
    }
    Some(Drive {
        driver: a.rotor(axis, pitch, meshes),
        driven: b.rotor(axis, pitch, meshes),
        ratio: a.teeth as f64 / b.teeth as f64,
        kind: "open_loop".into(),
        carrier,
        confidence: 0.86,
    })
}
