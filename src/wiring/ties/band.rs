//! Sweep the strap around the selected wires and place the latch.
use super::{length, Route, SIDES};
use crate::model::{
    math::{add, cross, dot, scale, sub, unit, V},
    Sections, Shape,
};
use std::f64::consts::TAU;

pub(super) struct Band {
    origin: V,
    axis: V,
    half: f64,
    normal: [V; SIDES],
    reach: [f64; SIDES],
}

impl Band {
    pub(super) fn new(origin: V, axis: V, width: f64) -> Self {
        let up = if axis[1].abs() < 0.99 {
            [0., 1., 0.]
        } else {
            [0., 0., 1.]
        };
        let right = unit(cross(up, axis)).unwrap();
        let top = cross(axis, right);
        Self {
            origin,
            axis,
            half: width * 0.5,
            normal: std::array::from_fn(|i| {
                let (s, c) = (i as f64 * TAU / SIDES as f64).sin_cos();
                sub(scale(top, c), scale(right, s))
            }),
            reach: [f64::NEG_INFINITY; SIDES],
        }
    }

    pub(super) fn enclose(&mut self, (name, path, radius): Route<'_>) -> Result<(), String> {
        let z = |p| dot(sub(p, self.origin), self.axis);
        let Some((&start, &end)) = path.first().zip(path.last()) else {
            return Err(format!("empty route for {name:?}"));
        };
        if z(start).abs() <= self.half || z(end).abs() <= self.half || z(start) * z(end) >= 0. {
            return Err(format!(
                "wire {name:?} must cross the full tie width away from either endpoint"
            ));
        }
        let sign = z(end).signum();
        for p in path.windows(2) {
            let (a, b) = (sign * z(p[0]), sign * z(p[1]));
            if a.min(b) >= self.half || a.max(b) <= -self.half {
                continue;
            }
            let d = sub(p[1], p[0]);
            let cos = (b - a) / length(d);
            if !(0.8660254..=1.000001).contains(&cos) {
                return Err(format!(
                    "wire {name:?} must cross the tie once and within 30 degrees of its axis"
                ));
            }
            // Enclose each projected ellipse by its major radius and clip
            // each centreline segment at both edges of the band.
            let clipped = |h: f64| {
                sub(
                    add(p[0], scale(d, ((h - a) / (b - a)).clamp(0., 1.))),
                    self.origin,
                )
            };
            let (first, last) = (clipped(-self.half), clipped(self.half));
            for (&n, r) in self.normal.iter().zip(&mut self.reach) {
                *r = r.max(dot(n, first).max(dot(n, last)) + radius / cos + 0.05);
            }
        }
        Ok(())
    }

    // Adjacent supporting lines bound a convex polygon. Offsetting all lines
    // equally gives the same strap thickness around long runs and tight bends.
    pub(super) fn corner(&self, i: usize, offset: f64) -> V {
        let j = (i + 1) % SIDES;
        let n = self.normal[i];
        let (s, c) = (TAU / SIDES as f64).sin_cos();
        let d = self.reach[i] + offset;
        let shift = (self.reach[j] + offset - d * c) / s;
        add(
            self.origin,
            add(scale(n, d), scale(cross(self.axis, n), shift)),
        )
    }

    fn point(&self, p: V, z: f64) -> V {
        scale(add(p, scale(self.axis, z)), 0.001)
    }

    pub(super) fn strap(&self, thick: f64) -> Shape {
        let sections = (0..=SIDES)
            .map(|i| {
                let inner = self.corner(i % SIDES, 0.);
                let outer = self.corner(i % SIDES, thick);
                vec![
                    self.point(inner, -self.half),
                    self.point(inner, self.half),
                    self.point(outer, self.half),
                    self.point(outer, -self.half),
                ]
            })
            .collect();
        // The identical start and end sections close the loop.
        loft(sections, false)
    }

    pub(super) fn latch(&self, thick: f64) -> Shape {
        let mid = scale(
            add(self.corner(0, thick), self.corner(SIDES - 1, thick)),
            0.5,
        );
        let up = self.normal[0];
        let right = cross(up, self.axis);
        let base = sub(mid, scale(up, thick * 0.35));
        let h = self.half;
        let profile = [
            [-h, 0.],
            [h, 0.],
            [h, h * 0.75],
            [h * 0.65, h * 1.1],
            [-h * 0.65, h * 1.1],
            [-h, h * 0.75],
        ];
        let sections = [-h * 1.35, h * 1.35]
            .into_iter()
            .map(|z| {
                profile
                    .map(|[x, y]| self.point(add(base, add(scale(right, x), scale(up, y))), z))
                    .to_vec()
            })
            .collect();
        loft(sections, true)
    }
}

fn loft(sections: Vec<Vec<V>>, capped: bool) -> Shape {
    Shape::SectionLoft(Sections {
        sections,
        cap_start: capped,
        cap_end: capped,
        flat_sides: true,
    })
}
