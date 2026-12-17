use super::{point, Hit, Sequence, Tracer, V, WHITE};

impl Tracer<'_> {
    fn gloss(&self, p: V, r: V, rough: f32, depth: u32, seq: &mut Sequence) -> V {
        if depth > 0 {
            let d = seq.gloss(r, rough);
            if let Some(h) = self.hit(p, d, f32::INFINITY, seq) {
                return self.shade(h, -d, depth - 1, seq).0;
            }
        }
        self.sky.reflected(r, rough)
    }

    pub(super) fn shade(&self, h: Hit, view: V, depth: u32, seq: &mut Sequence) -> (V, V) {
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
}
