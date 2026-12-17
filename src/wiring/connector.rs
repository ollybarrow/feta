//! Generic connector envelopes in pitch units. Local +Z faces the wires.
//! All dimensions are illustrative, independent of any manufacturer's series.
mod housing;
mod terminal;
#[cfg(test)]
mod tests;

use super::Connector;
use crate::model::{
    math::{add, cross, scale, V},
    Lathe, Part, Sections, Shape, Surface,
};

const GOLD: &str = "#E6AC51";
const STEEL: &str = "#AEBCC4";
const SEAL: &str = "#303640";
const DARK: &str = "#171D25";

pub(super) fn build(c: &Connector) -> Result<(Vec<Part>, Vec<V>), String> {
    if c.pins.is_empty()
        || !(1..=2).contains(&c.rows)
        || !c.pins.len().is_multiple_of(c.rows)
        || !c.pitch_mm.is_finite()
        || c.pitch_mm <= 0.
    {
        return Err("expected a positive pitch and one or two complete rows of pins".into());
    }
    let columns = c.pins.len() / c.rows;
    let mut frame = Frame {
        c,
        right: cross(c.up, c.exit),
        parts: vec![],
    };
    let grid: Vec<_> = (0..c.pins.len())
        .map(|i| {
            let x = (i % columns) as f64 - (columns - 1) as f64 / 2.;
            let y = (c.rows - 1) as f64 / 2. - (i / columns) as f64;
            [x, y]
        })
        .collect();
    let width = columns as f64;
    let height = c.rows as f64;
    match c.kind.as_str() {
        "plug" | "socket" | "header" => frame.housing(width, height, &grid),
        "terminal" | "splice" => frame.block(width, &grid),
        "anchor" => (),
        _ => return Err(format!("unknown connector kind {:?}", c.kind)),
    }
    let pins = grid.iter().map(|&[x, y]| frame.mm([x, y, 0.])).collect();
    Ok((frame.parts, pins))
}

struct Frame<'a> {
    c: &'a Connector,
    right: V,
    parts: Vec<Part>,
}

impl Frame<'_> {
    fn mm(&self, [x, y, z]: V) -> V {
        let xy = add(scale(self.right, x), scale(self.c.up, y));
        add(
            self.c.at_mm,
            scale(add(xy, scale(self.c.exit, z)), self.c.pitch_mm),
        )
    }

    fn point(&self, p: V) -> V {
        scale(self.mm(p), 0.001)
    }

    // Stations specify Z, width, height and corner chamfer. Each profile is
    // counterclockwise viewed from +Z and stations run front to back.
    fn prism(&self, [cx, cy]: [f64; 2], stations: &[[f64; 4]]) -> Shape {
        let sections = stations
            .iter()
            .map(|&[z, w, h, b]| {
                let (x, y) = (w / 2., h / 2.);
                [
                    [-x + b, -y],
                    [x - b, -y],
                    [x, -y + b],
                    [x, y - b],
                    [x - b, y],
                    [-x + b, y],
                    [-x, y - b],
                    [-x, -y + b],
                ]
                .map(|[u, v]| self.point([u + cx, v + cy, z]))
                .to_vec()
            })
            .collect();
        Shape::SectionLoft(Sections {
            sections,
            cap_start: true,
            cap_end: true,
            flat_sides: true,
        })
    }

    fn turned(&self, center: V, axis: V, profile: &[[f64; 2]], closed: bool) -> Shape {
        let pitch = self.c.pitch_mm / 1000.;
        Shape::Lathe(Lathe {
            origin: self.point(center),
            axis,
            profile: profile.iter().map(|row| row.map(|v| v * pitch)).collect(),
            segments: 20,
            closed,
        })
    }

    fn put(&mut self, label: &str, shape: Shape, color: &str, metal: bool) {
        self.parts.push(Part {
            name: format!("{} · {label}", self.c.name),
            color: Some(color.to_owned()),
            material: Some(Surface {
                metallic: Some(if metal { 0.88 } else { 0. }),
                roughness: Some(if metal { 0.28 } else { 0.52 }),
                ..Surface::default()
            }),
            shape,
        });
    }

    fn seal(&mut self, pin: &str, [x, y]: [f64; 2]) {
        let seal = self.turned(
            [x, y, 0.],
            self.c.exit,
            &[
                [-0.16, 0.],
                [-0.16, 0.39],
                [-0.10, 0.41],
                [-0.04, 0.40],
                [0., 0.36],
                [0., 0.],
            ],
            false,
        );
        self.put(&format!("seal {pin}"), seal, SEAL, false);
    }
}
