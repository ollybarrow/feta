//! Plug, socket and header housings with their individual contacts.
use super::{Frame, DARK, GOLD};

impl Frame<'_> {
    pub(super) fn housing(&mut self, w: f64, h: f64, grid: &[[f64; 2]]) {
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
}
