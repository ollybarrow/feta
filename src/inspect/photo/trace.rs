use super::{environment::Environment, sample::Sequence, World, V};
use crate::inspect::{
    bvh::{Bvh, Hit},
    material::Alpha,
    raster::alpha,
    shade::point,
};

const WHITE: V = V(1., 1., 1.);
/// Radiance is weighted by coverage until the pixel is resolved.
#[derive(Default)]
pub(super) struct Primary {
    pub color: V,
    pub normal: V,
    pub distance: f32,
    pub coverage: f32,
}

pub(super) struct Tracer<'a> {
    world: &'a World,
    accel: Bvh,
    sky: Environment,
    eps: f32,
    opaque: bool,
    up: V,
    floor: f32,
}

impl<'a> Tracer<'a> {
    pub fn new(world: &'a World, sky: Environment, up: V) -> Self {
        let floor = world
            .verts
            .iter()
            .map(|v| v.p.dot(up))
            .fold(f32::INFINITY, f32::min);
        Self {
            world,
            sky,
            up,
            floor,
            eps: world.size * 0.000002,
            opaque: world.tris.iter().all(|t| {
                let m = &world.surface.materials[t.mat];
                m.alpha == Alpha::Opaque && m.double
            }),
            accel: Bvh::new(world),
        }
    }
    // Opaque surfaces and surviving cutouts have full coverage. Blend materials
    // supply their actual opacity, including vertex colors and texture samples.
    fn layers(&self, o: V, d: V, max: f32) -> impl Iterator<Item = (Hit, Option<f32>)> + '_ {
        let mut min = self.eps;
        // Bound the walk even for many coincident shells.
        (0..64)
            .map_while(move |_| {
                let h = self.accel.hit(o, d, min, max)?;
                min = h.t + self.eps;
                Some(h)
            })
            .filter_map(move |h| {
                let t = &self.world.tris[h.index];
                let m = &self.world.surface.materials[t.mat];
                if !m.double && t.face.dot(d) >= 0. {
                    return None;
                }
                match m.alpha {
                    Alpha::Mask if alpha(self.world, t, h.bary) < m.cutoff => None,
                    Alpha::Blend => Some((h, Some(alpha(self.world, t, h.bary).clamp(0., 1.)))),
                    _ => Some((h, None)),
                }
            })
    }
    // Secondary rays and the original studio sweep use stochastic coverage.
    fn hit(&self, o: V, d: V, max: f32, seq: &mut Sequence) -> Option<Hit> {
        self.layers(o, d, max)
            .find_map(|(h, opacity)| opacity.is_none_or(|a| a > seq.value()).then_some(h))
    }
    fn shadow(&self, o: V, d: V, max: f32, seq: &mut Sequence) -> bool {
        if self.opaque {
            self.accel.occluded(o, d, self.eps, max)
        } else {
            self.hit(o, d, max, seq).is_some()
        }
    }
    fn visible(&self, p: V, seq: &mut Sequence) -> bool {
        let dir = self.sky.key;
        let r = 0.43 * seq.value().sqrt();
        !self.shadow(p, dir + seq.disc(dir, r), f32::INFINITY, seq)
    }
    pub fn primary(&self, o: V, d: V, depth: u32, seq: &mut Sequence, composite: bool) -> Primary {
        let mut sample = Primary::default();
        if !composite {
            if let Some(h) = self.hit(o, d, f32::INFINITY, seq) {
                let (color, normal) = self.shade(h, -d, depth, seq);
                return Primary {
                    color,
                    normal,
                    distance: h.t,
                    coverage: 1.,
                };
            }
            return sample;
        }

        // Explicit front-to-back compositing keeps a translucent pane smooth
        // even at one sample. The first visible surface guides reconstruction.
        for (h, opacity) in self.layers(o, d, f32::INFINITY) {
            let weight = (1. - sample.coverage) * opacity.unwrap_or(1.);
            if weight <= 0. {
                continue;
            }
            let (rgb, n) = self.shade(h, -d, depth, seq);
            if sample.coverage == 0. {
                sample.normal = n;
                sample.distance = h.t;
            }
            sample.color = sample.color + rgb * weight;
            sample.coverage += weight;
            if sample.coverage >= 1. {
                break;
            }
        }
        sample
    }

    fn gloss(&self, p: V, r: V, rough: f32, depth: u32, seq: &mut Sequence) -> V {
        if depth > 0 {
            let d = seq.gloss(r, rough);
            if let Some(h) = self.hit(p, d, f32::INFINITY, seq) {
                return self.shade(h, -d, depth - 1, seq).0;
            }
        }
        self.sky.reflected(r, rough)
    }

    fn shade(&self, h: Hit, view: V, depth: u32, seq: &mut Sequence) -> (V, V) {
        let t = &self.world.tris[h.index];
        let m = &self.world.surface.materials[t.mat];
        let s = point(self.world, t, h.bary, view);
        let n = s.n;
        if m.unlit {
            return (s.base, n);
        }
        let face = if t.face.dot(view) < 0. {
            -t.face
        } else {
            t.face
        };
        let p = s.p + face * self.eps;
        let ndv = n.dot(view).clamp(0., 1.);
        let fresnel = (1. - ndv).powi(5);
        let f0 = WHITE * (0.04 * (1. - s.metal)) + s.base * s.metal;
        let spec = f0 + (WHITE - f0) * (fresnel * (1. - s.rough));
        let mut result = V::ZERO;
        if s.metal < 1. {
            let direct = self.sky.diffuse(n);
            let incidence = self.sky.key.dot(n).max(0.);
            let light = if incidence > 0. && !self.visible(p, seq) {
                1. - 0.64 * incidence
            } else {
                1.
            };
            let mut fill = direct;
            // Follow a cosine-weighted diffuse bounce. Terminate on the
            // irradiance cache to keep work linear in the mirror depth.
            if depth > 0 {
                let dir = seq.hemisphere(n);
                if let Some(hit) = self.hit(p, dir, f32::INFINITY, seq) {
                    fill = self.shade(hit, -dir, 0, seq).0 * 0.78;
                }
            }
            let diffuse = direct * (0.52 * light) + fill * 0.48;
            result = s.base * (WHITE - spec) * diffuse * (1. - s.metal);
        }
        let mut r = n * (2. * ndv) - view;
        if r.dot(face) < 0. {
            r = (r - face * (2. * r.dot(face))).unit();
        }
        let reflection = self.gloss(p, r, s.rough, depth, seq);
        result = result + spec * reflection * (1. - 0.43 * s.rough * s.rough);
        if m.coat > 0. {
            let coat = m.coat * (0.04 + 0.96 * fresnel);
            result = result * (1. - coat) + self.gloss(p, r, m.coat_rough, depth, seq) * coat;
        }
        (result + s.emission, n)
    }

    pub fn ground(&self, o: V, d: V, seq: &mut Sequence) -> f32 {
        let slope = d.dot(self.up);
        if slope >= -0.001 {
            return 1.;
        }
        let t = (self.floor - o.dot(self.up)) / slope;
        if t <= 0. {
            return 1.;
        }
        let p = o + d * t + self.up * self.eps;
        let s = self.world.size;
        let rel = p - self.world.center;
        if rel.dot(rel) > 9. * s * s {
            return 1.;
        }
        let key = if self.visible(p, seq) { 1. } else { 0.67 };
        let dir = seq.hemisphere(self.up);
        let ao = self
            .hit(p, dir, 0.82 * s, seq)
            .map(|h| {
                let v = (1. - h.t / (0.82 * s)).max(0.);
                1. - 0.91 * v * v
            })
            .unwrap_or(1.);
        key * ao
    }
}
