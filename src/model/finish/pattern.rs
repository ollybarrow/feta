//! Tileable microstructure. Values describe pigment, local roughness,
//! local metalness and height before finite differencing.
use super::{maps::N, Preset};
use std::f32::consts::TAU;

fn random(x: usize, y: usize, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed;
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn cloud(u: f32, v: f32, f: usize, seed: u32) -> f32 {
    let x = u * f as f32;
    let y = v * f as f32;
    let grid = |a: usize, b: usize| random((x as usize + a) % f, (y as usize + b) % f, seed);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t * t * (3. - 2. * t);
    let row = |j| lerp(grid(0, j), grid(1, j), x.fract());
    lerp(row(0), row(1), y.fract())
}

fn fingerprint(u: f32, v: f32, seed: u32) -> f32 {
    let dx = (u - random(5, 1, seed) + 0.5).rem_euclid(1.) - 0.5;
    let dy = (v - random(7, 2, seed) + 0.5).rem_euclid(1.) - 0.5;
    let x = dx + dy * 0.3;
    let y = dy * 0.72;
    let radius = (x + 0.015 * (y * 35.).sin()).hypot(y);
    let loops = (radius * TAU * 43. + x * 35.).sin();
    (0.5 + 0.5 * loops) * (1. - (radius / 0.18).powi(2)).max(0.)
}

// Short, tapered gouges, with a slight slope in both axes.
fn scratches(u: f32, v: f32, seed: u32) -> f32 {
    let local = |x: f32| ((x + 0.5).rem_euclid(1.) - 0.5).abs();
    let streak = |x: f32, y: f32| {
        let line = (1. - local(y * 22.) * 12.).max(0.);
        let taper = (1. - local(x * 4. + (y * TAU * 5.).sin()) * 3.2).max(0.);
        line * taper * cloud(x.rem_euclid(1.), y.rem_euclid(1.), 18, seed)
    };
    streak(u, v + u * 0.09) + streak(v, u - v * 0.26)
}

pub(super) fn pixel(
    x: usize,
    y: usize,
    preset: Option<Preset>,
    seed: u32,
    strength: [f32; 7],
    edge: f32,
) -> [f32; 4] {
    let [scratch, wear, print, paint, fabric, machining, dirt] = strength;
    let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
    let grain = random(x, y, seed);
    let patch = cloud(u, v, 9, seed);
    let wear = wear * edge * (0.3 + 0.7 * grain);
    let stain = dirt * (patch * 0.8 + grain * 0.2).powi(2);
    let gouge = if scratch > 0. {
        scratch * scratches(u, v, seed)
    } else {
        0.
    };
    let oil = if print > 0. {
        print * fingerprint(u, v, seed)
    } else {
        0.
    };
    let peel = paint * (grain * 0.5 + 0.5 * cloud(u, v, 48, seed));
    let grooves =
        machining * (random(0, y, seed) * 0.5 + grain * 0.09 + 0.19 * (v * TAU * 83.).sin());
    let weave = if fabric > 0. {
        let (a, b) = ((u + v) * 28., (v - u + 1.) * 28.);
        let warp = (a.floor() + b.floor()).rem_euclid(4.) < 2.;
        let thread = if warp { a } else { b };
        fabric
            * (0.32 * if warp { 0. } else { 1. }
                + 0.43 * (thread.fract() - 0.5).abs() * 2.
                + 0.06 * (thread * TAU * 2.).cos()
                + 0.09 * grain)
    } else {
        0.
    };
    let leather = if preset == Some(Preset::WornBrownLeather) {
        let pores = (cloud(u, v, 65, seed) - 0.5).abs();
        0.2 * (1. - pores * 7.).max(0.) + 0.28 * grain + 0.32 * patch
    } else {
        0.
    };
    let pigment = 1.
        - stain * 0.63
        - oil * 0.27
        - gouge * 0.52
        - grooves * 0.16
        - peel * 0.12
        - weave * 0.52
        - leather * 0.62
        - wear * 0.36;
    let roughness = 1.
        - 0.22 * grain * (peel + grooves)
        - 0.22 * leather
        - 0.48 * weave
        - 0.53 * wear
        - 0.15 * gouge
        - 0.44 * oil
        - 0.12 * print;
    let height =
        0.11 * grooves + 0.45 * peel - 0.65 * gouge - 0.51 * wear - 0.16 * weave - 0.28 * leather
            + 0.32 * stain;
    [
        pigment,
        roughness,
        1. - 0.9 * stain - 0.6 * oil - 0.32 * wear,
        height,
    ]
}
