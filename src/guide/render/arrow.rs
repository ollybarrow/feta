use super::{Point, Vec3, AA, INK, PRINT};

pub(super) struct Guide {
    center: Point,
    tag_x: f64,
    direction: Point,
    travel: f64,
    nearest: f64,
    pub anchor: Option<[usize; 2]>,
    best: f64,
    tip: Point,
}

impl Guide {
    pub fn new(vertices: &[Vec3], delta: Point) -> Self {
        let mut tag_x = 0.;
        let center = std::array::from_fn(|i| {
            let min = vertices.iter().map(|v| v[i]).fold(f64::INFINITY, f64::min);
            let max = vertices
                .iter()
                .map(|v| v[i])
                .fold(f64::NEG_INFINITY, f64::max);
            // Prefer the left third, clear of common centre bores.
            if i == 0 {
                tag_x = (0.7 * min + 0.3 * max) / AA as f64;
            }
            (min + max) / (2. * AA as f64)
        });
        let travel = delta[0].hypot(delta[1]);
        Self {
            center,
            tag_x,
            direction: delta.map(|x| x / travel.max(1.)),
            travel,
            nearest: f64::INFINITY,
            anchor: None,
            best: f64::NEG_INFINITY,
            tip: center,
        }
    }

    // Keep the label on a visible pixel, even for a hole or concave part.
    // Find the moving edge near its centreline independently from the tag.
    pub fn include(&mut self, x: usize, y: usize) {
        let p = [x as f64 + 0.5, y as f64 + 0.5];
        let (dx, dy) = (p[0] - self.center[0], p[1] - self.center[1]);
        let distance = (p[0] - self.tag_x).powi(2) + dy * dy;
        if distance < self.nearest {
            self.nearest = distance;
            self.anchor = Some([x, y]);
        }
        if self.travel > 0. {
            let [u, v] = self.direction;
            let score = dx * u + dy * v - 1.5 * (dx * v - dy * u).abs();
            if score > self.best {
                self.best = score;
                self.tip = p;
            }
        }
    }

    pub fn paint(&self, rgb: &mut [u8], [w, h]: [usize; 2]) {
        if self.anchor.is_none() || self.travel <= 0. {
            return;
        }
        let [u, v] = self.direction;
        let scale = PRINT as f64;
        let [x0, y0] = self.tip.map(|v| v * scale);
        let start = (self.travel * 0.1).min(8.);
        let end = (self.travel - self.best).clamp(self.travel * 0.56, self.travel * 0.86);
        let shaft = (w.min(h) as f64 * 0.021).min(13.).min((end - start) * 0.18);
        let rim = (shaft * 0.20).max(1.) * scale;
        let [shaft, start, end] = [shaft, start, end].map(|v| v * scale);
        let [w, h] = [w * PRINT, h * PRINT];
        let head = shaft * 2.1;
        let range = |a: f64, b: f64, max: usize| {
            let margin = head + rim + 1.;
            (a.min(b) - margin) as usize..((a.max(b) + margin).ceil() as usize).min(max)
        };
        for y in range(y0, y0 + v * end, h) {
            for x in range(x0, x0 + u * end, w) {
                let dx = x as f64 + 0.5 - x0;
                let dy = y as f64 + 0.5 - y0;
                let along = dx * u + dy * v;
                let across = (dx * v - dy * u).abs();
                let stem =
                    ((along - start).min(0.).hypot(across) - shaft * 0.5).max(along - end + head);
                let point = ((across - (end - along) * 0.66) * 0.835).max(end - head - along);
                let d = stem.min(point);
                if d > rim + 0.5 {
                    continue;
                }
                let white = (rim + 0.5 - d).clamp(0., 1.);
                let dark = (0.5 - d).clamp(0., 1.);
                let i = (y * w + x) * 3;
                for (p, ink) in rgb[i..i + 3].iter_mut().zip(INK) {
                    let back = *p as f64 * (1. - white) + 255. * white;
                    *p = (back * (1. - dark) + ink as f64 * dark).round() as u8;
                }
            }
        }
    }
}
