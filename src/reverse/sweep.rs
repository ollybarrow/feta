//! Fit elliptical sweeps from world-space geometry. The first Fourier
//! harmonic of the perimeter gives its two radius vectors. A common phase
//! shift preserves triangle correspondence down the entire tube.
mod prism;
mod rings;
mod sections;
use crate::model::{loft, math::*, Mesh, Ring, Shape};
pub(super) use sections::fit as sections;
use std::f64::consts::TAU;

struct Section {
    center: V,
    a: V,
    b: V,
}

impl Section {
    fn measure(row: &[V], angles: &[(f64, f64)]) -> Self {
        let inv = 1. / row.len() as f64;
        let center = scale(row.iter().copied().fold([0.; 3], add), inv);
        let (mut a, mut b) = ([0.; 3], [0.; 3]);
        for (&p, &(s, c)) in row.iter().zip(angles) {
            let offset = sub(p, center);
            a = add(a, scale(offset, 2. * inv * c));
            b = add(b, scale(offset, 2. * inv * s));
        }
        Self { center, a, b }
    }
    fn axes(&self, (s, c): (f64, f64)) -> [V; 2] {
        [
            add(scale(self.a, c), scale(self.b, s)),
            sub(scale(self.b, c), scale(self.a, s)),
        ]
    }
    fn eccentricity(&self) -> f64 {
        let (a, b) = (dot(self.a, self.a), dot(self.b, self.b));
        (a - b).hypot(2. * dot(self.a, self.b)) / (a + b)
    }
}

pub(super) fn fit(m: &Mesh) -> Option<Shape> {
    let rows = rings::sections(m)?;
    // Thin cables can be only a few grid steps wide in a Packed mesh.
    // Screen for regular sampling at the larger of the model grid and
    // local tolerance. The final bidirectional test uses the user limit.
    let grid = super::basic::Bounds::new(m).span / 1024.;
    let n = rows[0].len();
    let angles: Vec<_> = (0..n)
        .map(|i| (TAU * i as f64 / n as f64).sin_cos())
        .collect();
    let sections: Vec<_> = rows.iter().map(|r| Section::measure(r, &angles)).collect();
    let mut rings: Vec<_> = sections
        .iter()
        .map(|f| Ring {
            center: f.center,
            radius: [1.; 2],
            twist: 0.,
        })
        .collect();
    // A tiny error in the centres of two closely spaced rings is
    // amplified into a large tilt at their outer radius. At each end
    // the tangent must be normal to the cap. Prefer that measured normal
    // if the first station spacing is small compared with its radius.
    let last = rings.len() - 1;
    if last >= 2 {
        for (i, j) in [(0, 1), (last, last - 1)] {
            let f = &sections[i];
            let normal = unit(cross(f.a, f.b))?;
            let d = sub(rings[i].center, rings[j].center);
            let radius2 = dot(f.a, f.a).min(dot(f.b, f.b));
            let along = dot(d, normal);
            if dot(d, d) < 0.25 * radius2 && along * along > 0.99 * dot(d, d) {
                rings[i].center = add(rings[j].center, scale(normal, along));
            }
        }
    }
    let tangents = loft::tangents(&rings).ok()?;
    let mut u = loft::initial_width(tangents[0]);
    // Choose the sample offset with orthogonal axes on the most eccentric
    // cross section. Resolve equivalent phases using the initial width.
    let anchor = sections
        .iter()
        .max_by(|a, b| a.eccentricity().total_cmp(&b.eccentricity()))?;
    let score = |&phase: &(f64, f64)| {
        let [a, b] = anchor.axes(phase);
        let norm = (dot(a, a) * dot(b, b)).sqrt();
        let x = sections[0].axes(phase)[0];
        let error = if anchor.eccentricity() < 0.002 {
            0.
        } else {
            dot(a, b).abs() / norm
        };
        error - dot(x, u) / dot(x, x).sqrt() * 1e-7
    };
    let phase = *angles.iter().min_by(|a, b| score(a).total_cmp(&score(b)))?;
    for (i, ring) in rings.iter_mut().enumerate() {
        let t = tangents[i];
        if i > 0 {
            u = loft::transport(u, tangents[i - 1], t)?;
        }
        let v = cross(t, u);
        let [a, b] = sections[i].axes(phase);
        let angle = (dot(a, v) - dot(b, u)).atan2(dot(a, u) + dot(b, v));
        let (s, c) = angle.sin_cos();
        let width = add(scale(u, c), scale(v, s));
        let height = sub(scale(v, c), scale(u, s));
        ring.radius = [dot(a, width), dot(b, height)];
        if ring.radius.iter().any(|r| *r <= 0. || !r.is_finite()) {
            return None;
        }
        ring.twist = angle.to_degrees();
        let radius = ring.radius[0].max(ring.radius[1]);
        let tol = grid.clamp(0.025 * radius, 0.18 * radius);
        for (&p, &(s, c)) in rows[i].iter().zip(&angles) {
            let delta = sub(
                sub(p, ring.center),
                add(scale(sections[i].a, c), scale(sections[i].b, s)),
            );
            if dot(delta, delta) > tol * tol {
                return None;
            }
        }
    }
    Some(Shape::Loft {
        rings,
        segments: Some(n),
    })
}

#[cfg(test)]
mod tests;
