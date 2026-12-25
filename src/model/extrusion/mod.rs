//! Native planar profile with through cuts. The contours remain editable
//! across rebuilds. Only the generated mesh is tessellated.
mod pocket;
pub(crate) use pocket::Pocket;
mod sample;
mod topology;
mod triangulate;
mod types;
mod walls;
use super::{
    math::{valid_coord, valid_length, V},
    Mesh,
};
pub use types::{Contour, Plane, ProfileExtrusion, P};

fn snap(x: f64) -> f64 {
    f64::from(x as f32)
}

impl ProfileExtrusion {
    fn contours(&self) -> impl Iterator<Item = &Contour> {
        std::iter::once(&self.profile).chain(&self.holes)
    }

    /// Use exactly the corners retained by the float32 mesh. In particular,
    /// a collinear point in the sketch can be a distinct corner after rounding.
    pub(crate) fn cut_rings(&self) -> Result<(Vec<Vec<P>>, f64), String> {
        let [u, v, _] = self.plane.axes();
        let mut rings = self.rings()?;
        let mut chord: f64 = 0.;
        let key = |p: P| p.map(|x| (x as f32).to_bits());
        for (ring, contour) in rings.iter_mut().zip(self.contours()) {
            let tol = 0.8 * self.tolerance;
            let deviation = sample::sagitta(contour, tol)?;
            let points = sample::sample(contour, tol)?;
            if deviation > 0. && points.len() != ring.len() {
                return Err("curve lost samples at mesh precision".into());
            }
            chord = chord.max(deviation);
            let mut nominal = std::collections::HashMap::new();
            for [x, y] in points {
                let p = [self.origin[u] + x, self.origin[v] + y];
                nominal.insert(key(p), p);
            }
            for p in ring {
                *p = *nominal.get(&key(*p)).ok_or("missing profile corner")?;
            }
        }
        topology::validate(&rings, self.tolerance)?;
        Ok((rings, chord))
    }

    pub(crate) fn rings(&self) -> Result<Vec<Vec<P>>, String> {
        let [u, v, w] = self.plane.axes();
        let base = self.origin[w];
        let end = base + self.distance;
        if self.holes.len() > 256
            || !valid_length(self.tolerance)
            || !valid_length(self.distance.abs())
            || !self.origin.into_iter().all(valid_coord)
            || !valid_coord(end)
        {
            return Err("invalid extrusion dimensions, tolerance or hole count".into());
        }
        if snap(base) == snap(end) {
            return Err("extrusion depth collapses at mesh precision".into());
        }
        let depth_error = (snap(base) - base).abs().max((snap(end) - end).abs());
        // Cover cancellation before the final f32 cast, especially when
        // large local offsets almost cancel an opposite world translation.
        let roundoff = 16.
            * f64::EPSILON
            * self
                .origin
                .into_iter()
                .map(f64::abs)
                .fold(self.distance.abs(), f64::max);
        let mut count = 0;
        let mut rings = Vec::new();
        for (i, contour) in self.contours().enumerate() {
            // The chord and the rounded mesh position together must fit
            // the requested deviation, including at both caps.
            let mut ring = sample::sample(contour, 0.8 * self.tolerance)?;
            count += ring.len();
            if count > 8192 {
                return Err("extrusion exceeds 8192 sampled points".into());
            }
            for p in &mut ring {
                let [x, y] = [self.origin[u] + p[0], self.origin[v] + p[1]];
                if !valid_coord(x) || !valid_coord(y) {
                    return Err("profile outside coordinate bounds".into());
                }
                *p = [snap(x), snap(y)];
                if (p[0] - x).hypot(p[1] - y).hypot(depth_error) + roundoff > 0.2 * self.tolerance {
                    return Err("mesh precision insufficient for tolerance, move nearer the origin or increase tolerance".into());
                }
            }
            topology::orient(&mut ring, i != 0)?;
            rings.push(ring);
        }
        topology::validate(&rings, self.tolerance)?;
        Ok(rings)
    }

    fn vector(&self, [x, y]: P, z: f64) -> V {
        let [u, v, w] = self.plane.axes();
        let mut out = [0.; 3];
        out[u] = x;
        out[v] = y;
        out[w] = z;
        out
    }

    fn cap(&self, mesh: &mut Mesh, rings: &[Vec<P>], caps: &[[u32; 3]], z: f64, end: bool) {
        let sign = if end { 1. } else { -1. };
        let normal = self.vector([0.; 2], sign * self.distance.signum());
        let offset = mesh.positions.len() as u32;
        for p in rings.iter().flatten() {
            mesh.vertex(self.vector(*p, z), normal);
        }
        for &face in caps {
            let mut triangle = face.map(|j| j + offset);
            if !end ^ self.reversed() {
                triangle.swap(1, 2);
            }
            mesh.indices.extend(triangle);
        }
    }

    fn reversed(&self) -> bool {
        (self.plane == Plane::Xz) ^ (self.distance < 0.)
    }
}

pub(super) fn build(mesh: &mut Mesh, spec: &ProfileExtrusion) -> Result<(), String> {
    let rings = spec.rings()?;
    let caps = triangulate::caps(&rings)?;
    let n = rings.iter().map(Vec::len).sum::<usize>();
    mesh.reserve(6 * n, 6 * (caps.len() + n));
    mesh.surface.keep_positions = true;
    let start = spec.origin[spec.plane.axes()[2]];
    let depths = [start, start + spec.distance];
    for (i, z) in depths.into_iter().enumerate() {
        spec.cap(mesh, &rings, &caps, z, i == 1);
    }
    for (i, (ring, contour)) in rings.iter().zip(spec.contours()).enumerate() {
        walls::append(mesh, spec, ring, contour, i != 0, depths);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
