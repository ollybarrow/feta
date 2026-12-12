use super::{Bounds, Hit, Triangle, V};

pub(super) struct Ray {
    origin: V,
    inverse: V,
    axis: usize,
    shear: V,
}

impl Ray {
    pub fn new(origin: V, dir: V) -> Self {
        let inverse = V(1. / dir.0, 1. / dir.1, 1. / dir.2);
        let V(x, y, z) = dir;
        let axis = if x.abs() > y.abs().max(z.abs()) {
            0
        } else if y.abs() > z.abs() {
            1
        } else {
            2
        };
        let V(u, v, w) = rotate(dir, axis);
        Self {
            origin,
            inverse,
            axis,
            shear: V(u / w, v / w, 1. / w),
        }
    }

    #[inline(always)]
    pub fn entry(&self, bounds: Bounds, min: f32, max: f32) -> f32 {
        let a = bounds.lo - self.origin;
        let b = bounds.hi - self.origin;
        let V(x, y, z) = self.inverse;
        // Pick near and far endpoints before multiplying. With a parallel
        // ray exactly on a slab, f32 max/min ignore the resulting 0 * inf.
        let (nx, fx) = if x < 0. { (b.0, a.0) } else { (a.0, b.0) };
        let (ny, fy) = if y < 0. { (b.1, a.1) } else { (a.1, b.1) };
        let (nz, fz) = if z < 0. { (b.2, a.2) } else { (a.2, b.2) };
        let enter = min.max(nx * x).max(ny * y).max(nz * z);
        let exit = max.min(fx * x).min(fy * y).min(fz * z);
        if enter <= exit {
            enter
        } else {
            f32::INFINITY
        }
    }

    // Shear into ray space before computing signed edge functions. Adjacent
    // triangles use the same projected endpoints even with opposite winding.
    #[inline(always)]
    pub fn intersection(&self, tri: &Triangle, min: f32, max: f32) -> Option<Hit> {
        let [a, b, c] = tri.vertices.map(|p| {
            let V(x, y, z) = rotate(p - self.origin, self.axis);
            V(x - self.shear.0 * z, y - self.shear.1 * z, z)
        });
        let u = b.0 * c.1 - b.1 * c.0;
        let v = c.0 * a.1 - c.1 * a.0;
        let w = a.0 * b.1 - a.1 * b.0;
        if u.min(v).min(w) < 0. && u.max(v).max(w) > 0. {
            return None;
        }
        let det = u + v + w;
        if det == 0. {
            return None;
        }
        let t = (u * a.2 + v * b.2 + w * c.2) * self.shear.2 / det;
        if !(t >= min && t <= max && t.is_finite()) {
            return None;
        }
        Some(Hit {
            index: tri.index as usize,
            t,
            bary: [u / det, v / det, w / det],
        })
    }
}

#[inline(always)]
fn rotate(V(x, y, z): V, axis: usize) -> V {
    match axis {
        0 => V(y, z, x),
        1 => V(z, x, y),
        _ => V(x, y, z),
    }
}
