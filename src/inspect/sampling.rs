use super::material::{Map, Surface};

impl Surface {
    pub fn sample(&self, m: Map, uv: [[f32; 2]; 2]) -> [f32; 4] {
        self.bilinear(m, uv, false)
    }
    pub fn color(&self, m: Map, uv: [[f32; 2]; 2]) -> [f32; 4] {
        self.bilinear(m, uv, true)
    }
    fn bilinear(&self, m: Map, uv: [[f32; 2]; 2], color: bool) -> [f32; 4] {
        let t = &self.textures[m.id];
        let im = &self.images[t.source];
        let [u, v] = uv[m.uv];
        let coord = |v: f32, extent: usize, wrap: u64| {
            let p = match wrap {
                33071 => v.clamp(0., 1.),
                33648 => 1. - (v.rem_euclid(2.) - 1.).abs(),
                _ => v.rem_euclid(1.),
            } * extent as f32
                - 0.5;
            let lo = p.floor() as i32;
            let s = extent as i32;
            let address = |i: i32| {
                if wrap == 10497 {
                    i.rem_euclid(s) as usize
                } else {
                    i.clamp(0, s - 1) as usize
                }
            };
            (address(lo), address(lo + 1), p - lo as f32)
        };
        let (x0, x1, fx) = coord(u, im.w, t.wrap[0]);
        let (y0, y1, fy) = coord(v, im.h, t.wrap[1]);
        let [a, b, c, d] = [
            y0 * im.w + x0,
            y0 * im.w + x1,
            y1 * im.w + x0,
            y1 * im.w + x1,
        ]
        .map(|i| {
            let px = im.pixels[i];
            if color {
                let [r, g, b, a] = px;
                [linear(r), linear(g), linear(b), a as f32 / 255.]
            } else {
                px.map(|x| x as f32 / 255.)
            }
        });
        std::array::from_fn(|i| {
            (1. - fy) * ((1. - fx) * a[i] + fx * b[i]) + fy * ((1. - fx) * c[i] + fx * d[i])
        })
    }
}

// Decode the four neighbouring texels before filtering, as on sRGB hardware.
pub(super) fn linear(v: u8) -> f32 {
    static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let x = i as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        })
    })[v as usize]
}

#[test]
fn color_and_data_channels_are_interpolated_in_their_linear_spaces() {
    use super::{image::Image, material::Texture};
    let surface = Surface {
        materials: Vec::new(),
        images: vec![Image {
            w: 2,
            h: 1,
            pixels: vec![[0, 128, 0, 255], [255, 128, 0, 0]],
        }],
        textures: vec![Texture {
            source: 0,
            wrap: [10497; 2],
        }],
    };
    let uv = [[0.5; 2]; 2];
    let map = Map { id: 0, uv: 0 };
    let c = surface.color(map, uv);
    assert_eq!([c[0], c[3]], [0.5; 2]);
    assert!((c[1] - 0.21586).abs() < 1e-5);
    assert!((surface.sample(map, uv)[1] - 128. / 255.).abs() < 1e-5);
}

pub(super) fn srgb(v: f32) -> u8 {
    let x = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (x * 255.).round() as u8
}
