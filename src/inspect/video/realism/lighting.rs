//! Softboxes and grazing edge lights evaluated in reflection space.
use super::{
    finish::{sample, Finish},
    Frame, Studio, V,
};
use crate::inspect::{sampling::srgb, shade::point};

fn panel(dir: V, light: V, width: f32, height: f32, blur: f32) -> f32 {
    let front = dir.dot(light);
    if front < 0.15 {
        return 0.;
    }
    let right = V::UP.cross(light).unit();
    let up = light.cross(right);
    let x = (dir.dot(right) / front).abs() - width;
    let y = (dir.dot(up) / front).abs() - height;
    let edge = ((x.max(y) / blur) + 0.5).clamp(0., 1.);
    1. - edge * edge * (3. - 2. * edge)
}

fn display(v: f32) -> u8 {
    let x = v.max(0.);
    srgb(((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0., 1.))
}

fn optical(p: V, dir: V, view: V, vis: f32) -> V {
    let r = (p.0 * p.0 + p.1 * p.1).sqrt();
    let ring = |c: f32, width: f32| (1. - ((r - c) / width).abs()).max(0.);
    let blue = V(0.025, 0.094, 0.23);
    let violet = V(0.087, 0.029, 0.16);
    let iris = blue
        * (0.12 * ring(0.78, 0.15) + 0.22 * ring(0.69, 0.009) + 0.4 * ring(0.87, 0.014))
        + violet * (0.32 * ring(0.6, 0.016) + 0.13 * ring(0.61, 0.13));
    let bright = panel(dir, V(-0.55, 0.45, 1.).unit(), 0.15, 0.11, 0.035);
    let ghost = panel(
        (dir + view * 0.19).unit(),
        V(-0.33, 0.29, 1.).unit(),
        0.11,
        0.084,
        0.025,
    );
    let strip = panel(dir, V(0.58, 0.26, 1.).unit(), 0.035, 0.26, 0.035);
    let under = panel(dir, V(0.38, -0.42, 1.).unit(), 0.105, 0.062, 0.028);
    let gleam = V(0.031, 0.12, 0.21) * bright
        + V(0.048, 0.049, 0.19) * ghost
        + V(0.044, 0.026, 0.12) * under
        + V(0.024, 0.08, 0.19) * strip;
    (gleam + iris + V(0.002, 0.005, 0.012) + blue * (0.14 * r.powi(6))) * (vis * 0.72 + 0.28)
}

impl Studio {
    pub(super) fn shade(
        &self,
        frame: &Frame<'_>,
        id: usize,
        weights: [f32; 3],
        ao: f32,
        pixel: f32,
    ) -> [u8; 4] {
        let (world, camera) = (frame.world, frame.camera);
        let tri = &world.tris[id];
        let hit = point(world, tri, weights, camera.toward);
        let kind = self.finishes[id];
        let (p, n, grain) = sample(frame, id, weights, &hit, kind, pixel);
        let v = camera.toward;
        let ndv = n.dot(v).clamp(0., 1.);
        let reflected = n * (2. * ndv) - v;
        let key = self.key.soft(hit.p, tri.face);
        let stage = frame.rest.unwrap_or(world);
        let position = (hit.p - stage.center) * (1. / stage.size);
        let falloff = (0.94 - position.0 * 0.71 + position.1 * 0.26).clamp(0.51, 1.45);
        let light = self.direction;
        let fill = V(0.91, 0.27, 0.65).unit();
        let rim = V(0.62, 0.55, -0.84).unit();
        let base = hit.base * grain;
        let blur = hit.rough * hit.rough + 0.015;
        let lobe = |axis: V| reflected.dot(axis).max(0.).powf(2.0 + 2.3 / blur);
        let soft = 1.8 * panel(reflected, light, 0.55, 0.38, blur * 3.) + 2.7 * lobe(light);
        let kicker = 4.0 * panel(reflected, rim, 0.105, 0.75, blur * 2.8) + 2.8 * lobe(rim);
        let edge = panel(
            reflected,
            V(-0.72, 0.4, -0.72).unit(),
            0.15,
            0.78,
            blur * 3.,
        );
        let sky = (0.5 + reflected.1 * 0.5).clamp(0., 1.);
        let diffuse = 0.115
            + 0.12 * n.1.max(0.)
            + 0.95 * n.dot(light).max(0.) * (0.15 + 0.85 * key)
            + 0.25 * n.dot(fill).max(0.)
            + 0.19 * n.dot(rim).max(0.);
        let front = 0.22 * panel(reflected, V(0.23, 0.41, 1.).unit(), 0.72, 0.15, blur * 4.);
        let boxes = V(1., 0.95, 0.91) * (soft * (0.15 + key * 0.85) + 2.5 * edge + front)
            + V(0.82, 0.9, 1.) * (kicker + 1.3 * lobe(fill));
        let ambient =
            0.046 + 0.49 * sky * sky + 0.15 * (reflected.0 * 3.7 + reflected.1 * 2.1).sin().abs();
        let spec = (boxes * (1. - hit.rough * 0.72) + V(1., 1., 1.) * ambient) * falloff;
        let fresnel = (1. - hit.n.dot(v).abs().min(1.)).powi(5);
        let f0 = base * hit.metal + V(0.037, 0.037, 0.037) * (1. - hit.metal);
        let gloss = f0 * (1. - fresnel) + V(1., 1., 1.) * (fresnel * (1. - hit.rough * 0.65));
        let occlusion = (1. - (1. - ao) * 2.2).clamp(0.15, 1.);
        let mut color = (base * ((1. - hit.metal) * diffuse * falloff) + spec * gloss) * occlusion
            + hit.emission;
        if let Finish::Optical { center, radius } = kind {
            color = optical((p - center) * (1. / radius), reflected, v, key);
        }
        if self.luxury {
            color = color * V(1.12, 0.99, 0.9) + boxes * 0.009;
        }
        if self.cinema {
            color = color * V(0.88, 0.87, 0.95);
        }
        [display(color.0), display(color.1), display(color.2), 255]
    }
}
