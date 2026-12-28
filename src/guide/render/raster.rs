use super::{cross, dot, sub, unit, Body, Color, Vec3, AA, INSTALLED, INSTALLED_SIDE, PAPER, SIDE};

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub depth: f32,
    pub face: u32,
}

pub(super) struct Face {
    pub part: usize,
    pub normal: Vec3,
    pub active: bool,
    pub fill: Color,
}

pub(super) struct Buffer {
    pub stride: usize,
    pub samples: Vec<Sample>,
    pub faces: Vec<Face>,
    work: usize,
}

impl Buffer {
    pub fn new([w, h]: [usize; 2]) -> Self {
        Self {
            stride: w * AA,
            samples: vec![
                Sample {
                    depth: f32::NEG_INFINITY,
                    face: 0
                };
                w * h * AA * AA
            ],
            faces: vec![Face {
                part: usize::MAX,
                normal: [0.; 3],
                active: false,
                fill: PAPER,
            }],
            work: 1_000_000_000,
        }
    }

    pub fn paint(
        &mut self,
        vertices: &[Vec3],
        body: &Body,
        id: usize,
        vertical: Vec3,
    ) -> Result<(), String> {
        for indices in body.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = indices.map(|i| vertices[i as usize]);
            let v = cross(sub(b, a), sub(c, a));
            if v[2].abs() < 1e-10 {
                continue;
            }
            let Some(normal) = unit(v.map(|x| x * v[2].signum())) else {
                continue;
            };
            let up = dot(vertical, normal) > 0.45;
            let fill = match (body.color, up) {
                (Some(color), true) => color,
                (Some(color), false) => color.map(|c| (c as f64 * SIDE).round() as u8),
                (None, true) => INSTALLED,
                (None, false) => INSTALLED_SIDE,
            };
            self.faces.push(Face {
                part: id,
                normal,
                active: body.color.is_some(),
                fill,
            });
            self.triangle(a, b, c, v[2])?;
        }
        Ok(())
    }

    fn triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, area: f64) -> Result<(), String> {
        let range = |axis: usize, n| {
            let lo = a[axis].min(b[axis]).min(c[axis]);
            let hi = a[axis].max(b[axis]).max(c[axis]);
            (lo - 0.5).ceil() as usize..((hi + 0.5) as usize).min(n)
        };
        let xs = range(0, self.stride);
        let ys = range(1, self.samples.len() / self.stride);
        self.work = self
            .work
            .checked_sub(xs.len() * ys.len())
            .ok_or("guide illustration too complex")?;
        let ab = sub(b, a);
        let ac = sub(c, a);
        let inv = area.recip();
        let face = self.faces.len() as u32 - 1;
        for y in ys {
            let dy = y as f64 + 0.5 - a[1];
            for x in xs.clone() {
                let dx = x as f64 + 0.5 - a[0];
                let u = (dx * ac[1] - dy * ac[0]) * inv;
                let v = (dy * ab[0] - dx * ab[1]) * inv;
                if u < -1e-9 || v < -1e-9 || u + v > 1. + 1e-9 {
                    continue;
                }
                let depth = (a[2] + ab[2] * u + ac[2] * v) as f32;
                let sample = &mut self.samples[y * self.stride + x];
                if depth > sample.depth {
                    *sample = Sample { depth, face };
                }
            }
        }
        Ok(())
    }
}
