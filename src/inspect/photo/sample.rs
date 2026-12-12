use super::V;
use std::f32::consts::TAU;

// Pixel-local low discrepancy sequences. A different scramble per dimension
// decorrelates the light, lens and scattering samples across worker threads.
fn scramble(mut k: u32) -> u32 {
    k ^= k >> 16;
    k = k.wrapping_mul(0x7feb352d);
    k ^= k >> 15;
    k = k.wrapping_mul(0x846ca68b);
    k ^ (k >> 16)
}
pub(super) struct Sequence {
    seed: u32,
    sample: u32,
    dim: usize,
}
impl Sequence {
    pub fn new(pixel: usize, sample: usize) -> Self {
        Self {
            seed: scramble(pixel as u32),
            sample: sample as u32,
            dim: 0,
        }
    }
    pub fn value(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(0x9e3779b9);
        // A randomly shifted rank-1 lattice. Independent dimensions for
        // primary jitter prevent persistent diagonal lines on thin features.
        const STEPS: [u32; 8] = [
            0xc13fa9a9, 0x91e10da5, 0x9e3779b9, 0x6a09e667, 0x51ba43a3, 0xa54ff53b, 0x3c6ef373,
            0xbb67ae85,
        ];
        let step = STEPS[self.dim % STEPS.len()];
        self.dim += 1;
        let v = self
            .sample
            .wrapping_mul(step)
            .wrapping_add(scramble(self.seed));
        ((v >> 8) as f32) * (1. / 16777216.)
    }
    pub fn disc(&mut self, axis: V, radius: f32) -> V {
        let t = if axis.1.abs() < 0.95 { V::UP } else { V::FRONT };
        let u = t.cross(axis).unit();
        let v = axis.cross(u);
        let (s, c) = (TAU * self.value()).sin_cos();
        (u * c + v * s) * radius
    }
    pub fn hemisphere(&mut self, axis: V) -> V {
        let v = self.value();
        self.disc(axis, v.sqrt()) + axis * (1. - v).sqrt()
    }
    pub fn gloss(&mut self, axis: V, rough: f32) -> V {
        let u = self.value();
        let radius = rough * rough * (u / (1.01 - u)).sqrt();
        (axis + self.disc(axis, radius)).unit()
    }
}
