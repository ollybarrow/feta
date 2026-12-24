//! Uncompressed vector marks in millimetres. The clip includes a shared
//! strip beyond each seam, leaving room for ticks in the paper margins.
use super::{Layout, Panel, Point, BLEED, MARGIN, PT};
use std::fmt::Write;

const NAVY: &str = "0.075 0.157 0.239";
const TEAL: &str = "0 0.394 0.408";
const MARK: &str = "0.78 0.20 0.05";

fn label(s: &mut String, [x, y]: Point, size: f64, bold: bool, color: &str, text: &str) {
    let font = if bold { 2 } else { 1 };
    // User part names must never be interpreted as PDF operators.
    let mut escaped = String::new();
    for c in text.chars() {
        if matches!(c, '(' | ')' | '\\') {
            escaped.push('\\');
        }
        escaped.push(if c.is_ascii_graphic() || c == ' ' {
            c
        } else {
            '?'
        });
    }
    writeln!(
        s,
        "BT /F{font} {size} Tf {color} rg {x:.4} {y:.4} Td ({escaped}) Tj ET"
    )
    .unwrap();
}

fn line(s: &mut String, [x, y]: Point, [u, v]: Point) {
    writeln!(s, "{x:.4} {y:.4} m {u:.4} {v:.4} l").unwrap();
}

fn scales(s: &mut String, [w, h]: Point) {
    let (x, y) = (w - 63., h / 2. - 25.);
    label(s, [x, 20.], 3., true, TEAL, "50 mm");
    writeln!(s, "{TEAL} RG 0.22 w").unwrap();
    line(s, [x, 14.], [x + 50., 14.]);
    line(s, [10., y], [10., y + 50.]);
    for i in 0..=10 {
        let d = f64::from(i) * 5.;
        let t = if i % 2 == 0 { 3. } else { 1.5 };
        line(s, [x + d, 14.], [x + d, 14. + t]);
        line(s, [10., y + d], [10. + t, y + d]);
    }
    s.push_str("S\n");
}

fn outline(s: &mut String, panel: &Panel, [dx, dy]: Point) {
    writeln!(s, "{NAVY} RG 0.22 w 1 j").unwrap();
    for ring in &panel.paths {
        for (i, [x, y]) in ring.iter().enumerate() {
            let op = if i == 0 { "m" } else { "l" };
            writeln!(s, "{:.4} {:.4} {op}", x + dx, y + dy).unwrap();
        }
        s.push_str("h S\n");
    }
    writeln!(s, "{MARK} RG 0.16 w").unwrap();
    for (i, &[x, y]) in panel.marks.iter().enumerate() {
        let mut arm: f64 = 4.;
        for (j, [a, b]) in panel.marks.iter().enumerate() {
            if i != j {
                arm = arm.min(0.4 * (x - a).hypot(y - b));
            }
        }
        let (x, y) = (x + dx, y + dy);
        line(s, [x - arm, y], [x + arm, y]);
        line(s, [x, y - arm], [x, y + arm]);
    }
    s.push_str("S\n");
}

impl Layout {
    pub(super) fn page_stream(
        &self,
        p: &Panel,
        paper: &str,
        col: usize,
        row: usize,
        offset: Point,
    ) -> String {
        let [w, h] = self.page;
        let [left, bottom] = MARGIN;
        let mut s = format!("{PT:.9} 0 0 {PT:.9} 0 0 cm\n");
        label(&mut s, [12., h - 13.], 3., true, TEAL, &p.heading);
        let title = if p.name.chars().count() > 23 {
            format!("{}...", p.name.chars().take(20).collect::<String>())
        } else {
            p.name.to_owned()
        };
        label(&mut s, [12., h - 22.], 5.6, true, NAVY, &title);
        label(
            &mut s,
            [w - 63., h - 13.],
            3.,
            true,
            TEAL,
            &format!(
                "1:1     /     {paper}     /     {} of {}",
                row * self.grid[0] + col + 1,
                self.count()
            ),
        );
        label(
            &mut s,
            [w - 63., h - 21.],
            3.3,
            true,
            NAVY,
            &format!(
                "Row {} of {}     Column {} of {}",
                row + 1,
                self.grid[1],
                col + 1,
                self.grid[0]
            ),
        );
        label(
            &mut s,
            [12., h - 27.],
            2.9,
            false,
            NAVY,
            &format!(
                "{:.2} x {:.2} mm      /      {}      /      {} centres",
                p.size[0],
                p.size[1],
                p.orientation,
                p.marks.len()
            ),
        );
        label(
            &mut s,
            [12., 20.],
            3.3,
            true,
            NAVY,
            "Print at 100%     /     Check both 50 mm scales",
        );
        let note = if self.count() > 1 {
            "Trim one side of each seam to the ticks. Align the overlaps."
        } else {
            "Mark crosshairs only. Check the fit against your part."
        };
        label(&mut s, [12., 13.5], 3., false, NAVY, note);
        scales(&mut s, self.page);
        if self.count() > 1 {
            writeln!(s, "{NAVY} RG 0.17 w").unwrap();
            for x in [left, w - left] {
                for y in [bottom, h - bottom] {
                    let u = (x - w / 2.).signum();
                    let v = (y - h / 2.).signum();
                    line(&mut s, [x + u * 7., y], [x + u * 11., y]);
                    line(&mut s, [x, y + v * 7.], [x, y + v * 11.]);
                }
            }
            s.push_str("S\n");
        }
        let [a, b] = self.step.map(|d| d + 2. * BLEED);
        writeln!(s, "q {} {} {a} {b} re W n", left - BLEED, bottom - BLEED).unwrap();
        outline(&mut s, p, offset);
        s.push_str("Q\n");
        s
    }
}
