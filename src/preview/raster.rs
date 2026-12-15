use super::camera::Vertex;

pub(super) type Palette = [[u8; 3]; 256];

pub(super) fn palette(material: [f32; 4]) -> Result<Palette, String> {
    if material.iter().any(|v| !(0.0..=1.0).contains(v)) {
        return Err("material channels must be finite and between 0 and 1".into());
    }
    if material[3] != 1.0 {
        return Err("preview requires an opaque material".into());
    }
    Ok(std::array::from_fn(|i| {
        std::array::from_fn(|axis| {
            let v = (i as f64 / 255.) * f64::from(material[axis]);
            if v <= 0.0031308 {
                (255. * 12.92 * v).round() as u8
            } else {
                (255. * (1.055 * v.powf(1. / 2.4) - 0.055)).round() as u8
            }
        })
    }))
}

fn edge(a: Vertex, b: Vertex, x: f64, y: f64) -> f64 {
    (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
}

pub(super) struct Image {
    size: usize,
    pub depths: Vec<f64>,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(size: usize) -> Self {
        Self {
            size,
            depths: vec![f64::NEG_INFINITY; size * size],
            pixels: [231u8, 237, 239].repeat(size * size),
        }
    }

    pub fn draw(&mut self, [a, b, c]: [Vertex; 3], palette: &Palette) {
        let area = edge(a, b, c.x, c.y);
        if area == 0. {
            return;
        }
        let last = self.size as isize - 1;
        let xmin = ((a.x.min(b.x).min(c.x) - 0.5).ceil() as isize).max(0);
        let xmax = ((a.x.max(b.x).max(c.x) - 0.5).floor() as isize).min(last);
        let ymin = ((a.y.min(b.y).min(c.y) - 0.5).ceil() as isize).max(0);
        let ymax = ((a.y.max(b.y).max(c.y) - 0.5).floor() as isize).min(last);
        for y in ymin..=ymax {
            for x in xmin..=xmax {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let wa = edge(b, c, px, py) / area;
                let wb = edge(c, a, px, py) / area;
                let wc = edge(a, b, px, py) / area;
                if wa.min(wb).min(wc) < -1e-10 {
                    continue;
                }
                let i = y as usize * self.size + x as usize;
                let depth = wa * a.depth + wb * b.depth + wc * c.depth;
                if depth > self.depths[i] {
                    self.depths[i] = depth;
                    let light = (wa * a.light + wb * b.light + wc * c.light).clamp(0., 1.);
                    self.pixels[i * 3..i * 3 + 3]
                        .copy_from_slice(&palette[(255. * light).round() as usize]);
                }
            }
        }
    }
}
