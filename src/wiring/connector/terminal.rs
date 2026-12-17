//! Terminal blocks and splices.
use super::{Frame, DARK, STEEL};
use crate::model::{Sections, Shape};

impl Frame<'_> {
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

    pub(super) fn block(&mut self, w: f64, grid: &[[f64; 2]]) {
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
