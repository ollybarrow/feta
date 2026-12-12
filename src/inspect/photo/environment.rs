use super::{hdr::Map, V};
use std::f32::consts::{PI, TAU};

// Low-order spherical harmonics for diffuse irradiance, plus a filtered
// radiance pyramid for glossy misses. All values remain scene-linear.
pub(in crate::inspect) struct Environment {
    pub(in crate::inspect) maps: Vec<Map>,
    pub(in crate::inspect) sh: [V; 9],
    pub(in crate::inspect) side: V,
    pub(in crate::inspect) up: V,
    pub(in crate::inspect) front: V,
    pub key: V,
}

fn basis(V(x, y, z): V) -> [f32; 9] {
    [
        1.,
        x,
        y,
        z,
        x * y,
        x * z,
        y * z,
        3. * y * y - 1.,
        x * x - z * z,
    ]
}

fn direction(u: f32, v: f32) -> V {
    let (a, b) = ((u - 0.5) * TAU).sin_cos();
    let (s, c) = (v * PI).sin_cos();
    V(a * s, c, b * s)
}

fn studio(d: V) -> V {
    let softbox = |center: V, w: f32, h: f32| {
        let n = center.unit();
        let x = V::UP.cross(n).unit();
        let y = n.cross(x);
        let z = d.dot(n).max(0.001);
        let a = d.dot(x) / (w * z);
        let b = d.dot(y) / (h * z);
        1. / (1. + a.powi(16) + b.powi(16))
    };
    let bounce = (-d.1 * 3.5).clamp(0., 1.);
    V(0.08, 0.084, 0.093)
        + V(0.44, 0.42, 0.39) * bounce
        + V(0.42, 0.46, 0.52) * d.1.max(0.)
        + V(5.9, 5.6, 5.25) * softbox(V(0.42, 1., 0.63), 0.83, 0.29)
        + V(4.3, 4.6, 5.) * softbox(V(-0.92, 0.36, -0.23), 0.21, 0.9)
        + V(6.7, 6.8, 7.) * softbox(V(0.14, 0.44, -1.), 0.78, 0.13)
        + V(1.8, 1.75, 1.7) * softbox(V(1., 0.27, -0.31), 0.29, 0.39)
        + V(2.6, 2.55, 2.5) * softbox(V(-0.51, 0.19, 1.), 0.065, 0.6)
}

fn down(m: &Map) -> Map {
    let (w, h) = (m.w.div_ceil(2), m.h.div_ceil(2));
    let rgb = (0..w * h)
        .map(|i| {
            let a = (i / w) * 2 * m.w + (i % w) * 2;
            let b = a + usize::from((i % w) * 2 + 1 < m.w);
            let row = if (i / w) * 2 + 1 < m.h { m.w } else { 0 };
            (m.rgb[a] + m.rgb[b] + m.rgb[a + row] + m.rgb[b + row]) * 0.25
        })
        .collect();
    Map { w, h, rgb }
}

impl Environment {
    pub fn new(front: V, up: V, rotation: f32, map: Option<Map>) -> Self {
        let (s, c) = rotation.rem_euclid(360.).to_radians().sin_cos();
        let front = (front * c + up.cross(front) * s).unit();
        let side = up.cross(front).unit();
        let default = map.is_none();
        let mut map = map.unwrap_or_else(|| {
            let (w, h) = (512, 256);
            let rgb = (0..w * h)
                .map(|i| {
                    studio(direction(
                        ((i % w) as f32 + 0.5) / w as f32,
                        ((i / w) as f32 + 0.5) / h as f32,
                    ))
                })
                .collect();
            Map { w, h, rgb }
        });
        // Bound rare outliers (including malicious exponents) before mip filtering.
        let ceiling = V(65504., 65504., 65504.);
        for v in &mut map.rgb {
            *v = v.min(ceiling);
        }
        let mut maps = vec![map];
        while maps.last().unwrap().w.max(maps.last().unwrap().h) > 2 {
            maps.push(down(maps.last().unwrap()));
        }
        let grid = maps.iter().find(|m| m.w.max(m.h) <= 512).unwrap();
        let mut sh = [V::ZERO; 9];
        let mut key = V(0.42, 1., 0.63).unit();
        let mut peak = 0.;
        let mut weight = 0.;
        // Integrate over a sphere even if the source is just one texel.
        let (gw, gh) = (grid.w.max(128), grid.h.max(64));
        for i in 0..gw * gh {
            let u = ((i % gw) as f32 + 0.5) / gw as f32;
            let v = ((i / gw) as f32 + 0.5) / gh as f32;
            let d = direction(u, v);
            let rgb = grid.sample(u, v);
            let w = (PI * v).sin();
            weight += w;
            let power = rgb.dot(V(0.21, 0.72, 0.07)) * d.1;
            if !default && power > peak && d.1 > 0.1 {
                key = d;
                peak = power;
            }
            for (k, b) in basis(d).into_iter().enumerate() {
                sh[k] = sh[k] + rgb * (w * b);
            }
        }
        // Inverse squared basis norms times the clamped-cosine convolution.
        for (v, k) in sh
            .iter_mut()
            .zip([1., 2., 2., 2., 3.75, 3.75, 3.75, 0.3125, 0.9375])
        {
            *v = *v * (k / weight);
        }
        Self {
            maps,
            sh,
            side,
            up,
            front,
            key: side * key.0 + up * key.1 + front * key.2,
        }
    }
    fn local(&self, d: V) -> V {
        V(d.dot(self.side), d.dot(self.up), d.dot(self.front))
    }
    pub fn diffuse(&self, n: V) -> V {
        let k = basis(self.local(n));
        let mut e = self.sh[0];
        for (a, b) in self.sh.iter().zip(k).skip(1) {
            e = e + *a * b;
        }
        e.max(V::ZERO)
    }
    pub fn reflected(&self, dir: V, rough: f32) -> V {
        let V(x, y, z) = self.local(dir);
        let u = x.atan2(z) / TAU + 0.5;
        let v = y.clamp(-1., 1.).acos() / PI;
        let lod = (rough * rough * self.maps[0].w as f32 * 0.34)
            .max(1.)
            .log2()
            .min((self.maps.len() - 1) as f32);
        let a = self.maps[lod as usize].sample(u, v);
        let b = self.maps[(lod.ceil() as usize).min(self.maps.len() - 1)].sample(u, v);
        let mix = rough.powi(3);
        (a + (b - a) * lod.fract()) * (1. - mix) + self.diffuse(dir) * mix
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constant_low_resolution_light_is_isotropic() {
        let rgb = V(0.5, 1., 2.);
        let env = Environment::new(
            V::FRONT,
            V::UP,
            37.,
            Some(Map {
                w: 2,
                h: 1,
                rgb: vec![rgb; 2],
            }),
        );
        for n in [V::UP, -V::UP, V::FRONT, V(1., 0., 0.)] {
            let err = env.diffuse(n) - rgb;
            assert!(err.dot(err) < 1e-5, "{n:?} {err:?}");
            assert_eq!(env.reflected(n, 0.).array(), rgb.array());
        }
    }
}
