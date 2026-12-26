//! Recover four lines from the pixel transitions, then map their intersections
//! to the measured rectangle. Pixels use edge coordinates, positive Y down.
use super::{Point, Result};

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

// y = m*x + c for horizontal sides. Exchange x and y for verticals.
struct Line(f64, f64);

impl Line {
    fn fit(points: &[Point], start: Point, end: Point, axis: usize) -> Result<Self> {
        let other = 1 - axis;
        let span = sub(end, start);
        if span[axis].abs() < 32. || span[other].abs() > 0.75 * span[axis].abs() {
            return Err("use a larger upright template with four distinct sides".into());
        }
        let mut n = 0.;
        let (mut x, mut y, mut xx, mut xy) = (0., 0., 0., 0.);
        for p in points {
            // Only take crossings along the dependent axis, one per scanline.
            let u = p[axis] - start[axis];
            let v = p[other] - start[other];
            let t = u / span[axis];
            if p[axis].fract() != 0.
                && (0.05..=0.95).contains(&t)
                && (v - t * span[other]).abs() <= 2.
            {
                x += u;
                y += v;
                xx += u * u;
                xy += u * v;
                n += 1.;
            }
        }
        if n < 0.78 * span[axis].abs() || n * xx <= x * x {
            return Err("incomplete or curved template edge".into());
        }
        let m = (n * xy - x * y) / (n * xx - x * x);
        Ok(Self(m, start[other] + (y - m * x) / n - m * start[axis]))
    }

    fn meet(&self, vertical: &Self) -> Point {
        let x = (vertical.0 * self.1 + vertical.1) / (1. - vertical.0 * self.0);
        [x, self.0 * x + self.1]
    }
}

pub(super) struct Frame {
    pub corners: [Point; 4],
    width: Point,
    height: Point,
    weights: Point,
    size: Point,
}

impl Frame {
    pub fn fit(edge: &[Point], size: Point) -> Result<Self> {
        let [tl, tr, br, bl] = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]| {
            let score = |p: Point| x * p[0] + y * p[1];
            *edge
                .iter()
                .max_by(|a, b| score(**a).total_cmp(&score(**b)))
                .unwrap()
        });
        let top = Line::fit(edge, tl, tr, 0)?;
        let bottom = Line::fit(edge, bl, br, 0)?;
        let left = Line::fit(edge, tl, bl, 1)?;
        let right = Line::fit(edge, tr, br, 1)?;
        let corners = [
            top.meet(&left),
            top.meet(&right),
            bottom.meet(&right),
            bottom.meet(&left),
        ];
        let [o, x, q, y] = corners;
        let (width, height) = (sub(x, o), sub(y, o));
        let det = cross(width, height);
        if !det.is_finite()
            || det < 512.
            || corners.iter().enumerate().any(|(i, &a)| {
                let b = corners[(i + 1) % 4];
                let c = corners[(i + 2) % 4];
                cross(sub(b, a), sub(c, b)) < 0.25 * det
            })
        {
            return Err("degenerate template quadrilateral".into());
        }
        // In the affine basis of the first two sides the corners are
        // (0,0), (1,0), (s,t), (0,1). Fix the one remaining corner with
        // a rational map which is identity for a parallelogram.
        let s = cross(sub(q, o), height) / det;
        let t = cross(width, sub(q, o)) / det;
        let frame = Self {
            corners,
            width,
            height,
            size,
            weights: [(t - 1.) / s, (s - 1.) / t],
        };
        // A four-corner fit alone also accepts a damaged or notched edge.
        for &p in edge {
            if !(0..4).any(|i| {
                let a = corners[i];
                let d = sub(corners[(i + 1) % 4], a);
                let v = sub(p, a);
                let length = d[0].hypot(d[1]);
                let u = (v[0] * d[0] + v[1] * d[1]) / length;
                (-0.8..=length + 0.8).contains(&u) && cross(v, d).abs() <= 0.8 * length
            }) {
                return Err("template must have a straight, unbroken rectangular perimeter".into());
            }
        }
        Ok(frame)
    }

    pub fn project(&self, p: Point) -> Result<Point> {
        let v = sub(p, self.corners[0]);
        let det = cross(self.width, self.height);
        let s = cross(v, self.height) / det;
        let t = cross(self.width, v) / det;
        let [a, b] = self.weights;
        let den = 1. + s * a + t * b;
        if !(0.25..=4.).contains(&den) {
            return Err("perspective too steep for reliable measurements".into());
        }
        Ok([
            self.size[0] * (s * (1. + a) / den - 0.5),
            self.size[1] * (0.5 - t * (1. + b) / den),
        ])
    }

    pub fn pitch(&self) -> Result<f64> {
        let mut pitch = 0_f64;
        for [x, y] in self.corners {
            let world = self.project([x, y])?;
            for neighbor in [[x + 1., y], [x, y + 1.], [x - 1., y], [x, y - 1.]] {
                let [a, b] = sub(self.project(neighbor)?, world);
                pitch = pitch.max(a.hypot(b));
            }
        }
        Ok(pitch)
    }
}
