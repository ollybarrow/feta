//! Both passes visit exactly the same pixel centres in triangle order.
use super::{charge, Camera, Mesh, Result};
use crate::model::math::sub;

pub(super) struct Hit {
    pub(super) pixel: usize,
    pub(super) depth: f64,
    pub(super) s: f64,
    pub(super) t: f64,
}

pub(super) fn samples(
    mesh: &Mesh,
    camera: &Camera,
    size: usize,
    budget: &mut usize,
    mut visit: impl FnMut([u32; 3], Hit),
) -> Result<()> {
    let points: Vec<_> = mesh.positions.iter().map(|&p| camera.project(p)).collect();
    for &face in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| points[i as usize]);
        let u = sub(b, a);
        let v = sub(c, a);
        let denominator = u[0] * v[1] - v[0] * u[1];
        if denominator.abs() < 1e-12 {
            continue;
        }
        let span = |k: usize| {
            let lo = a[k].min(b[k]).min(c[k]).floor() as usize;
            let hi = a[k].max(b[k]).max(c[k]).ceil() as usize;
            lo.min(size)..hi.min(size)
        };
        let (xs, ys) = (span(0), span(1));
        if xs.is_empty() || ys.is_empty() {
            continue;
        }
        charge(budget, xs.len() * ys.len())?;
        for y in ys {
            for x in xs.clone() {
                let dx = x as f64 + 0.5 - a[0];
                let dy = y as f64 + 0.5 - a[1];
                let s = (dx * v[1] - dy * v[0]) / denominator;
                let t = (dy * u[0] - dx * u[1]) / denominator;
                if s < -1e-10 || t < -1e-10 || s + t > 1. + 1e-10 {
                    continue;
                }
                let depth = a[2] + s * u[2] + t * v[2];
                visit(
                    face,
                    Hit {
                        pixel: y * size + x,
                        depth,
                        s,
                        t,
                    },
                );
            }
        }
    }
    Ok(())
}
