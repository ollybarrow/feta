//! Pair two fitted faces at common parameters before closing the contour.
//! Each original section remains a station, even along a straight span.
use super::patch::Patches;
use super::{locate, patches, point, Axes, Layout, SplineSurface};
use crate::model::{
    math::{dot, sub, V},
    Sections,
};

struct Face {
    axes: Axes,
    net: Patches,
}

impl Face {
    fn sample(&self, u: f64, v: f64) -> V {
        let (i, s) = locate(&self.axes.u, u);
        let (j, t) = locate(&self.axes.v, v);
        point(&self.net[j][i], s, t)
    }

    fn prepare(surface: &SplineSurface, shared: &mut Axes) -> Result<Self, String> {
        let axes = surface.axes()?;
        let net = patches(surface, &axes);
        let layout = Layout::new(&net, surface.tolerance)?;
        // Reuse the subdivision of each bicubic patch. Preserve f64 fractions
        // here because the f32 texture coordinates can round to a nearby knot.
        for (out, axis, counts, limit) in [
            (&mut shared.u, &axes.u, layout.u, 128),
            (&mut shared.v, &axes.v, layout.v, 1024),
        ] {
            if counts.iter().sum::<usize>() >= limit {
                return Err("solid loft resolution exceeded, relax tolerance or split part".into());
            }
            for (ab, n) in axis.windows(2).zip(counts) {
                out.extend((0..n).map(|k| ab[0] + (ab[1] - ab[0]) * (k as f64 / n as f64)));
            }
            out.push(1.);
        }
        Ok(Self { axes, net })
    }
}

impl SplineSurface {
    pub(crate) fn close_sections(
        &self,
        lower: &Self,
        down: V,
        reverse: bool,
    ) -> Result<(Sections, f64), String> {
        let mut shared = Axes {
            u: vec![],
            v: vec![],
        };
        let top = Face::prepare(self, &mut shared)?;
        let bottom = Face::prepare(lower, &mut shared)?;
        for axis in [&mut shared.u, &mut shared.v] {
            axis.sort_unstable_by(f64::total_cmp);
            axis.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        }
        // Two points per column, two triangles per edge per interval,
        // and two triangulated caps. Keep the output under 100k triangles.
        if shared.u.len() > 128 || shared.v.len() > 1024 || shared.u.len() * shared.v.len() > 25_000
        {
            return Err("paired sections exceed loft budget, relax tolerance or split part".into());
        }
        let mut depth = f64::INFINITY;
        let mut sections = Vec::with_capacity(shared.v.len());
        for v in shared.v {
            let mut ring = Vec::with_capacity(2 * shared.u.len());
            let mut back = Vec::with_capacity(shared.u.len());
            for &u in &shared.u {
                let a = top.sample(u, v);
                let b = bottom.sample(u, v);
                let separation = dot(sub(b, a), down);
                if separation <= 0. {
                    return Err("section faces cross or collapse between measurements".into());
                }
                depth = depth.min(separation);
                ring.push(a);
                back.push(b);
            }
            ring.extend(back.into_iter().rev());
            if reverse {
                ring.reverse();
            }
            sections.push(ring);
        }
        Ok((
            Sections {
                sections,
                cap_start: true,
                cap_end: true,
                flat_sides: false,
            },
            depth,
        ))
    }
}
