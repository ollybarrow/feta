//! Model the finished laminate and the copper artwork in board coordinates.
//! A PCB point (x, y) is (x, height, y) in the Y-up Feta scene.
use super::spec::{Board, Component, P};
use crate::model::{Indexed, Part, Shape, Surface};
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use std::f64::consts::TAU;

fn outline([x, y]: P, [w, h]: P, shape: &str) -> Vec<P> {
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
struct Solid {
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    indices: Vec<u32>,
}

impl Solid {
    fn point(&mut self, [x, z]: P, y: f64, n: [f64; 3]) {
        self.positions.push([x * 0.001, y * 0.001, z * 0.001]);
        self.normals.push(n);
    }
    // Outer rim and clockwise bores. Split cap and side normals at the edges.
    fn extrude(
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
    fn part(self, name: String, color: &str, metal: bool) -> Part {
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

fn transform(c: &Component, shape: Vec<P>) -> Vec<P> {
    shape.into_iter().map(|p| c.point(p)).collect()
}

fn board(b: &Board) -> Result<Part, String> {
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

fn components(c: &Component, b: &Board, parts: &mut Vec<Part>) -> Result<(), String> {
    let [w, h, height] = c.body_mm;
    let header = c.footprint.starts_with("Header_1x");
    let mut contacts = Solid::default();
    let mut metal = Solid::default();
    for p in &c.pads {
        let edge = transform(c, outline(p.at_mm, p.size_mm, &p.shape));
        let holes = if p.drill_mm > 0. {
            vec![outline(c.point(p.at_mm), [p.drill_mm; 2], "circle")]
        } else {
            vec![]
        };
        contacts.extrude(edge.clone(), holes.clone(), 0., 0.05)?;
        if p.drill_mm > 0. {
            contacts.extrude(edge, holes, -b.thickness_mm - 0.05, -b.thickness_mm)?;
        }
        if header {
            let side = (p.drill_mm * 0.62).clamp(0.15, 0.65);
            metal.extrude(
                transform(c, outline(p.at_mm, [side; 2], "rect")),
                vec![],
                -b.thickness_mm - 1.,
                height + 6.05,
            )?;
        }
    }
    if !contacts.indices.is_empty() {
        parts.push(contacts.part(format!("{} pads", c.reference), "#E2AB52", true));
    }
    if c.footprint != "TestPoint" {
        let mut body = Solid::default();
        body.extrude(
            transform(c, outline([0.; 2], [w, h], "rect")),
            vec![],
            0.05,
            height + 0.05,
        )?;
        parts.push(body.part(c.reference.clone(), &c.color, false));
    }
    if matches!(c.footprint.as_str(), "R_0805" | "C_0805" | "LED_0805") {
        for side in [-1., 1.] {
            metal.extrude(
                transform(
                    c,
                    outline([side * w * 0.415, 0.], [0.2 * w, h + 0.03], "rect"),
                ),
                vec![],
                0.05,
                height + 0.08,
            )?;
        }
    } else if matches!(c.footprint.as_str(), "SOIC_8" | "DIP_8") {
        for p in &c.pads {
            let x = p.at_mm[0];
            let len = (x.abs() - w / 2.).max(0.1);
            metal.extrude(
                transform(
                    c,
                    outline(
                        [x - x.signum() * len / 2., p.at_mm[1]],
                        [len + 0.22, 0.38],
                        "rect",
                    ),
                ),
                vec![],
                0.05,
                0.4,
            )?;
        }
    } else if c.footprint == "Terminal_2" {
        for p in &c.pads {
            metal.extrude(
                outline(c.point(p.at_mm), [3.; 2], "circle"),
                vec![],
                height + 0.05,
                height + 0.38,
            )?;
        }
    }
    if !metal.indices.is_empty() {
        parts.push(metal.part(
            format!("{} contacts", c.reference),
            if header { "#F5C453" } else { "#C2CBD2" },
            true,
        ));
    }
    Ok(())
}

pub(super) fn geometry(b: &Board) -> Result<Vec<Part>, String> {
    let mut parts = vec![board(b)?];
    let mut copper: [Vec<Vec<P>>; 2] = [vec![], vec![]];
    for trace in &b.traces {
        let bottom = trace.layer == "B.Cu";

        for pair in trace.points_mm.windows(2) {
            let [x, z] = pair[0];
            let dx = pair[1][0] - x;
            let dz = pair[1][1] - z;
            let len = dx.hypot(dz);
            let [c, s] = [dx / len, dz / len];
            let ring = outline(
                [len / 2., 0.],
                [len + trace.width_mm, trace.width_mm],
                "oval",
            )
            .into_iter()
            .map(|[a, b]| [x + c * a - s * b, z + s * a + c * b])
            .collect();
            copper[usize::from(bottom)].push(ring);
        }
    }
    // Fuse track ends and branches on each side, then trim the artwork
    // to the pad outlines. Leave the plated bores open through both layers.
    for (side, tracks) in ["F.Cu", "B.Cu"].into_iter().zip(copper) {
        if tracks.is_empty() {
            continue;
        }
        let y = if side == "B.Cu" {
            -b.thickness_mm - 0.035
        } else {
            0.
        };
        let mut masks = vec![];
        for c in &b.components {
            for pad in &c.pads {
                if side == "F.Cu" || pad.drill_mm > 0. {
                    masks.push(transform(c, outline(pad.at_mm, pad.size_mm, &pad.shape)));
                }
            }
        }
        for hole in &b.holes {
            masks.push(outline(hole.at_mm, [hole.diameter_mm; 2], "circle"));
        }
        let mut solid = Solid::default();
        for shape in tracks.overlay(&masks, OverlayRule::Difference, FillRule::NonZero) {
            let mut rings = shape.into_iter();
            if let Some(outer) = rings.next() {
                let holes = rings
                    .map(|mut h| {
                        h.reverse();
                        h
                    })
                    .collect();
                solid.extrude(outer, holes, y, y + 0.035)?;
            }
        }
        if !solid.indices.is_empty() {
            parts.push(solid.part(format!("PCB {side}"), "#62C39B", true));
        }
    }
    for c in &b.components {
        components(c, b, &mut parts)?;
    }
    Ok(parts)
}
