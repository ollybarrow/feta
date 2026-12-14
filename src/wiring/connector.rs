//! Generic connector envelopes in pitch units. Local +Z faces the wires.
//! All dimensions are illustrative, independent of any manufacturer's series.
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

    fn housing(&mut self, w: f64, h: f64, grid: &[[f64; 2]]) {
        let header = self.c.kind == "header";
        let socket = self.c.kind == "socket";
        let fallback = if header {
            "#242936"
        } else if socket {
            "#3C5063"
        } else {
            "#ECEADC"
        };
        let plastic = self.c.color.as_deref().unwrap_or(fallback);
        let face = if header { -1. } else { -2.4 };
        let body = if header {
            self.prism(
                [0.; 2],
                &[
                    [face, w, h, 0.12],
                    [-0.94, w + 0.10, h + 0.10, 0.15],
                    [-0.22, w + 0.10, h + 0.10, 0.15],
                    [-0.16, w, h, 0.12],
                ],
            )
        } else {
            self.prism(
                [0.; 2],
                &[
                    [face, w + 0.16, h + 0.12, 0.13],
                    [-2.30, w + 0.34, h + 0.30, 0.18],
                    [-1.05, w + 0.34, h + 0.30, 0.18],
                    [-0.95, w + 0.54, h + 0.50, 0.20],
                    [-0.65, w + 0.54, h + 0.50, 0.20],
                    [-0.55, w + 0.24, h + 0.20, 0.14],
                    [-0.16, w + 0.24, h + 0.20, 0.14],
                ],
            )
        };
        self.put("housing", body, plastic, false);
        if !header {
            // Low catch on the socket and a raised spring tab on the plug.
            let y = h / 2. + 0.15;
            let latch = if socket {
                self.prism(
                    [0., y + 0.09],
                    &[[-2.1, 0.92, 0.18, 0.04], [-1.72, 0.92, 0.18, 0.04]],
                )
            } else {
                self.prism(
                    [0., y + 0.15],
                    &[
                        [-2.18, 0.82, 0.16, 0.04],
                        [-2., 0.82, 0.30, 0.06],
                        [-1.80, 0.82, 0.30, 0.06],
                        [-1.75, 0.82, 0.14, 0.04],
                        [-1.16, 0.82, 0.14, 0.04],
                    ],
                )
            };
            self.put("latch", latch, plastic, false);
        }
        // The index mark follows pin one, even when the housing is rolled.
        let mark = self.prism(
            [grid[0][0], h / 2. + if header { 0.07 } else { 0.12 }],
            &[[-0.49, 0.28, 0.04, 0.01], [-0.27, 0.08, 0.04, 0.01]],
        );
        self.put(
            "index",
            mark,
            if socket || header { "#FFCA67" } else { DARK },
            false,
        );
        for (i, &xy) in grid.iter().enumerate() {
            let pin = &self.c.pins[i];
            self.seal(pin, xy);
            let contact = if socket {
                self.turned(
                    [xy[0], xy[1], face],
                    self.c.exit,
                    &[
                        [-0.34, 0.32],
                        [-0.29, 0.37],
                        [0., 0.37],
                        [0., 0.19],
                        [-0.28, 0.19],
                        [-0.34, 0.24],
                    ],
                    true,
                )
            } else {
                let tip = face - if header { 2.2 } else { 1.06 };
                self.prism(
                    xy,
                    &[
                        [tip, 0.12, 0.12, 0.02],
                        [tip + 0.14, 0.25, 0.25, 0.03],
                        [face, 0.25, 0.25, 0.03],
                    ],
                )
            };
            self.put(&format!("contact {pin}"), contact, GOLD, true);
        }
    }

    // The insulating insert has one octagonal pad per screw, joined by
    // narrow webs. Sweeping along X keeps the end caps simple at any pitch.
    fn insert(&self, pins: &[[f64; 2]]) -> Shape {
        let mut sections = Vec::new();
        for &[x, y] in pins {
            for (dx, h) in [
                (-0.46, 0.04),
                (-0.38, 0.26),
                (-0.28, 0.36),
                (0.28, 0.36),
                (0.38, 0.26),
                (0.46, 0.04),
            ] {
                sections.push(
                    [[-h, -0.07], [h, -0.07], [h, 0.], [-h, 0.]]
                        .map(|[dy, z]| self.point([x + dx, y + dy, z]))
                        .to_vec(),
                );
            }
        }
        Shape::SectionLoft(Sections {
            sections,
            cap_start: true,
            cap_end: true,
            flat_sides: true,
        })
    }

    fn block(&mut self, w: f64, grid: &[[f64; 2]]) {
        let screw = self.c.kind == "terminal";
        let plastic = self
            .c
            .color
            .as_deref()
            .unwrap_or(if screw { "#18725D" } else { "#474E57" });
        for (row, pins) in grid.chunks(grid.len() / self.c.rows).enumerate() {
            let y = pins[0][1];
            let front = -1.3 - row as f64;
            let back = if screw { -0.07 } else { -0.16 };
            let body = self.prism(
                [0., y],
                &[
                    [front, w + 0.04, 0.86, 0.08],
                    [front + 0.07, w + 0.18, 1., 0.10],
                    [back - 0.07, w + 0.18, 1., 0.10],
                    [back, w + 0.04, 0.86, 0.08],
                ],
            );
            self.put(&format!("block {}", row + 1), body, plastic, false);
            if screw {
                self.put(
                    &format!("insert {}", row + 1),
                    self.insert(pins),
                    DARK,
                    false,
                );
            }
        }
        for (i, &[x, y]) in grid.iter().enumerate() {
            let pin = &self.c.pins[i];
            let z = -0.75 - (i * self.c.rows / grid.len()) as f64;
            if screw {
                let head = self.turned(
                    [x, y + 0.50, z],
                    self.c.up,
                    &[
                        [0., 0.],
                        [0., 0.32],
                        [0.05, 0.34],
                        [0.12, 0.34],
                        [0.16, 0.30],
                        [0.16, 0.],
                    ],
                    false,
                );
                self.put(&format!("screw {pin}"), head, STEEL, true);
                let slot = self.prism(
                    [x, y + 0.67],
                    &[[z - 0.04, 0.58, 0.02, 0.005], [z + 0.04, 0.58, 0.02, 0.005]],
                );
                self.put(&format!("slot {pin}"), slot, DARK, false);
            } else {
                self.seal(pin, [x, y]);
                let lever = self.prism(
                    [x, y + 0.63],
                    &[
                        [z - 0.46, 0.62, 0.14, 0.05],
                        [z - 0.37, 0.72, 0.26, 0.08],
                        [z + 0.31, 0.72, 0.26, 0.08],
                        [z + 0.40, 0.66, 0.12, 0.04],
                    ],
                );
                self.put(&format!("lever {pin}"), lever, "#F77B26", false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        generate,
        math::{dot, sub},
        valid_name,
    };
    use std::collections::{HashMap, HashSet};

    fn sample(kind: &str) -> Connector {
        Connector {
            kind: kind.into(),
            name: "J1".into(),
            at_mm: [30., 40., 50.],
            exit: [1., 0., 0.],
            up: [0., 1., 0.],
            rows: 2,
            pitch_mm: 4.,
            pins: ["A1", "A2", "B1", "B2"].map(str::to_owned).to_vec(),
            part: None,
            color: Some("#2293BD".into()),
        }
    }

    #[test]
    fn anchor_grid_is_centered_and_follows_the_exit_frame() {
        let (parts, pins) = build(&sample("anchor")).unwrap();
        assert!(parts.is_empty());
        assert_eq!(
            pins,
            [
                [30., 42., 52.],
                [30., 42., 48.],
                [30., 38., 52.],
                [30., 38., 48.]
            ]
        );
    }

    #[test]
    fn rejects_incomplete_or_invalid_pin_grids() {
        let mut c = sample("plug");
        c.pins.pop();
        assert!(build(&c).is_err());
        c.rows = 0;
        assert!(build(&c).is_err());
        c.rows = 1;
        c.pitch_mm = 0.;
        assert!(build(&c).is_err());
        assert!(build(&sample("unknown")).is_err());
    }

    #[test]
    fn every_housing_uses_named_closed_solids_behind_the_pin_plane() {
        for kind in ["plug", "socket", "header", "terminal", "splice"] {
            let mut c = sample(kind);
            c.exit = [0.6, 0., 0.8];
            let (parts, pins) = build(&c).unwrap();
            assert_eq!(parts[0].color, c.color);
            assert!(parts.len() <= 5 + 2 * pins.len());
            assert!(parts.iter().any(|p| p.name.ends_with("B2")));
            let mut names = HashSet::new();
            for part in &parts {
                assert!(valid_name(&part.name) && names.insert(&part.name));
                let mesh = generate(part).unwrap();
                for p in &mesh.positions {
                    let along = dot(sub(scale(p.map(f64::from), 1000.), c.at_mm), c.exit);
                    assert!(along < 1e-4, "{kind}: {}", part.name);
                }
                // Hard edges and lathe seams duplicate vertex positions.
                let mut edges = HashMap::new();
                let mut volume = 0.;
                for f in mesh.indices.as_chunks::<3>().0 {
                    let [a, b, d] = f.map(|i| mesh.positions[i as usize]);
                    volume += dot(a.map(f64::from), cross(b.map(f64::from), d.map(f64::from)));
                    for (u, v) in [(a, b), (b, d), (d, a)] {
                        *edges
                            .entry((u.map(f32::to_bits), v.map(f32::to_bits)))
                            .or_insert(0) += 1;
                    }
                }
                assert!(volume > 0., "{kind}: {}", part.name);
                for (&(a, b), &count) in &edges {
                    assert_eq!(count, 1);
                    assert_eq!(edges.get(&(b, a)), Some(&1), "{kind}: {}", part.name);
                }
            }
        }
    }
}
