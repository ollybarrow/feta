//! Extrusion of the board, pads, copper traces and mechanical panels.
use super::{Board, P};
use crate::model::{Indexed, Part, Shape, Surface};
use std::f64::consts::TAU;

pub(super) fn outline([x, y]: P, [w, h]: P, shape: &str) -> Vec<P> {
    if shape == "rect" {
        return [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]
            .map(|[a, b]| [x + a * w / 2., y + b * h / 2.])
            .to_vec();
    }
    let r = w.min(h) * 0.5;
    let dx = w / 2. - r;
    let dy = h / 2. - r;
    (0..24)
        .map(|i| {
            let (s, c) = ((i as f64 + 0.5) * TAU / 24.).sin_cos();
            [x + r * c + dx * c.signum(), y + r * s + dy * s.signum()]
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Solid {
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    indices: Vec<u32>,
}

impl Solid {
    pub(super) fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    fn point(&mut self, [x, z]: P, y: f64, n: [f64; 3]) {
        self.positions.push([x * 0.001, y * 0.001, z * 0.001]);
        self.normals.push(n);
    }
    // Outer rim and clockwise bores. Split cap and side normals at the edges.
    pub(super) fn extrude(
        &mut self,
        outer: Vec<P>,
        holes: Vec<Vec<P>>,
        lo: f64,
        hi: f64,
    ) -> Result<(), String> {
        let mut points = outer;
        let mut starts = Vec::new();
        for h in holes {
            starts.push(points.len());
            points.extend(h.into_iter().rev());
        }
        // Use the same precision as the emitted vertices when choosing cap
        // diagonals. A rotated row of drills can otherwise produce slivers
        // between points that become collinear in the saved mesh.
        let projected: Vec<_> = points
            .iter()
            .map(|p| p.map(|x| f64::from((x * 0.001) as f32)))
            .collect();
        let flat: Vec<_> = projected.iter().flatten().copied().collect();
        let triangles = earcutr::earcut(&flat, &starts, 2)
            .map_err(|_| "failed to triangulate board contours")?;
        if triangles.is_empty() {
            return Err("empty board contour".into());
        }
        for top in [false, true] {
            let first = self.positions.len() as u32;
            for &p in &points {
                self.point(
                    p,
                    if top { hi } else { lo },
                    [0., if top { 1. } else { -1. }, 0.],
                );
            }
            for &[a, b, c] in triangles.as_chunks::<3>().0 {
                let [u, v, w] = [a, b, c].map(|i| projected[i]);
                let area = (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0]);
                let f = if (area > 0.) == top {
                    [a, c, b]
                } else {
                    [a, b, c]
                };
                self.indices.extend(f.map(|i| first + i as u32));
            }
        }
        let mut first = 0;
        for last in starts.into_iter().chain([points.len()]) {
            for i in first..last {
                let a = points[i];
                let b = points[if i + 1 == last { first } else { i + 1 }];
                let n = [b[1] - a[1], 0., a[0] - b[0]];
                let j = self.positions.len() as u32;
                self.point(a, hi, n);
                self.point(b, hi, n);
                self.point(a, lo, n);
                self.point(b, lo, n);
                self.indices.extend([j, j + 1, j + 2, j + 2, j + 1, j + 3]);
            }
            first = last;
        }
        Ok(())
    }
    pub(super) fn part(self, name: String, color: &str, metal: bool) -> Part {
        Part {
            name,
            color: Some(color.into()),
            material: Some(Surface {
                metallic: Some(if metal { 0.78 } else { 0. }),
                roughness: Some(if metal { 0.32 } else { 0.55 }),
                ..Surface::default()
            }),
            shape: Shape::Mesh(Indexed {
                positions: self.positions,
                indices: self.indices,
                normals: Some(self.normals),
                colors: None,
                texcoords: None,
            }),
        }
    }
}

/// Extrude a rectangular mechanical panel with rectangular and round
/// openings. Callers check that cutouts are internal and disjoint in XZ.
pub(crate) fn drilled_panel(
    name: &str,
    size: [f64; 2],
    height: [f64; 2],
    cutouts: &[(P, P, bool)],
    color: &str,
    metal: bool,
) -> Result<Part, String> {
    let mut solid = Solid::default();
    let holes = cutouts
        .iter()
        .map(|&(at, dimensions, round)| {
            if !round {
                return outline(at, dimensions, "rect");
            }
            // Resolve large bores more finely than PCB vias to reduce bias
            // in minimum clearance and net volume measurements.
            let radius = dimensions[0] * 0.5;
            let sides = ((radius.sqrt() * 48.).ceil() as usize)
                .clamp(64, 512)
                .next_multiple_of(4);
            (0..sides)
                .map(|i| {
                    let (s, c) = ((i as f64 + 0.5) * TAU / sides as f64).sin_cos();
                    [at[0] + radius * c, at[1] + radius * s]
                })
                .collect()
        })
        .collect();
    solid.extrude(outline([0.; 2], size, "rect"), holes, height[0], height[1])?;
    Ok(solid.part(name.to_owned(), color, metal))
}

pub(super) fn board(b: &Board) -> Result<Part, String> {
    let [w, h] = b.size_mm;
    let mut drilled: Vec<_> = b
        .holes
        .iter()
        .map(|hole| (hole.at_mm, hole.diameter_mm))
        .collect();
    for c in &b.components {
        for p in &c.pads {
            if p.drill_mm > 0. {
                drilled.push((c.point(p.at_mm), p.drill_mm));
            }
        }
    }
    // A bore must leave a continuous outer rim and distinct inner loops.
    for (i, &([x, y], d)) in drilled.iter().enumerate() {
        if x.min(w - x).min(y).min(h - y) <= d / 2.
            || drilled[..i]
                .iter()
                .any(|&([a, b], r)| (a - x).hypot(b - y) <= (d + r) * 0.5)
        {
            return Err("board drills must be separate and fully inside the outline".into());
        }
    }
    let holes = drilled
        .into_iter()
        .map(|(at, d)| outline(at, [d, d], "circle"))
        .collect();
    let mut solid = Solid::default();
    solid.extrude(
        outline([w / 2., h / 2.], b.size_mm, "rect"),
        holes,
        -b.thickness_mm,
        0.,
    )?;
    Ok(solid.part("PCB".into(), "#10765A", false))
}
