//! Estimate the cap plane and sample the outer radial envelope of the side
//! faces. Period, tooth depth and duty cycle all have to agree around a turn.
use super::{length, Mesh};
use crate::model::math::{add, cross, dot, scale, sub, unit, V};
use std::{collections::BTreeMap, f64::consts::TAU, sync::OnceLock};

pub(super) struct Gear {
    pub index: usize,
    pub center: V,
    pub axis: V,
    pub width: f64,
    pub root: f64,
    pub tip: f64,
    pub teeth: usize,
}
type Triangle = [V; 3];
type Point = [f64; 2];
const N: usize = 2048;

fn normal([a, b, c]: Triangle) -> V {
    cross(sub(b, a), sub(c, a))
}

fn cap_normal(tris: impl Iterator<Item = Triangle>) -> Option<V> {
    // Quantized unoriented directions, weighted by area rather than triangle
    // count so a detailed tooth flank cannot outweigh a flat cap.
    let mut votes = BTreeMap::new();
    let mut total = 0.;
    for t in tris {
        let n = normal(t);
        let Some(dir) = unit(n) else { continue };
        let key = dir.map(|v| (v * 20.).round() as i8);
        let rev = key.map(|v| -v);
        let bin = votes.entry(key.max(rev)).or_insert([0.; 3]);
        *bin = if key > rev {
            add(*bin, n)
        } else {
            sub(*bin, n)
        };
        total += length(n);
    }
    let best = votes
        .into_values()
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))?;
    if length(best) < total * 0.1 {
        return None;
    }
    unit(best)
}

fn profile_center(tris: impl Iterator<Item = Triangle>, axis: V) -> Option<V> {
    let mut center = [0.; 3];
    let mut area = 0.;
    for t in tris {
        let n = normal(t);
        let weight = dot(axis, n).abs();
        if weight < length(n) * 0.99 {
            continue;
        }
        area += weight;
        center = add(center, scale(add(t[0], add(t[1], t[2])), weight));
    }
    (area > 0.).then(|| scale(center, 1. / (3. * area)))
}

fn det(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn radius(p: Point) -> f64 {
    p[0].hypot(p[1])
}
fn ray_table() -> &'static [Point; N] {
    static RAYS: OnceLock<[Point; N]> = OnceLock::new();
    RAYS.get_or_init(|| {
        std::array::from_fn(|i| {
            let (s, c) = (i as f64 * TAU / N as f64).sin_cos();
            [c, s]
        })
    })
}
fn edge(radii: &mut [f64; N], mut a: Point, mut b: Point, tip: f64) {
    if radius(a).min(radius(b)) < 0.25 * tip || a[0] * b[0] + a[1] * b[1] <= 0. {
        return;
    }
    if det(a, b) < 0. {
        std::mem::swap(&mut a, &mut b);
    }
    let numerator = det(a, b);
    if numerator == 0. {
        return;
    }
    let index = |p: Point| p[1].atan2(p[0]) * N as f64 / TAU;
    let start = index(a);
    let end = index(b);
    let delta = [b[0] - a[0], b[1] - a[1]];
    let stop = if end < start { end + N as f64 } else { end };
    let rays = ray_table();
    for i in start.ceil() as i32..=stop.floor() as i32 {
        let i = i.rem_euclid(N as i32) as usize;
        let r = numerator / det(rays[i], delta);
        if r <= tip * 1.0001 {
            radii[i] = radii[i].max(r);
        }
    }
}

fn count(radii: &[f64; N], root: f64, tip: f64) -> Option<usize> {
    let mid = (root + tip) / 2.;
    let rising: Vec<_> = (0..N)
        .filter(|&i| radii[i] >= mid && radii[(i + N - 1) % N] < mid)
        .collect();
    let n = rising.len();
    if !(6..=128).contains(&n) {
        return None;
    }
    let pitch = TAU * mid / n as f64;
    // Reject faceted cylinders and star-shaped handles with deep lobes.
    if !(0.17..=1.05).contains(&((tip - root) / pitch)) {
        return None;
    }
    let expected = N as f64 / n as f64;
    for i in 0..n {
        let start = rising[i];
        let period = (rising[(i + 1) % n] + N - start) % N;
        if (period as f64 - expected).abs() > 1. + 0.08 * expected {
            return None;
        }
        let high = (start..start + period)
            .filter(|j| radii[j % N] >= mid)
            .count();
        if !(0.15..=0.85).contains(&(high as f64 / period as f64)) {
            return None;
        }
    }
    Some(n)
}

pub(super) fn fit(index: usize, m: &Mesh) -> Option<Gear> {
    if m.indices.len() < 72 || m.positions.len() < 24 {
        return None;
    }
    if m.indices.iter().any(|&i| i as usize >= m.positions.len()) {
        return None;
    }
    let tris = m
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| tri.map(|i| m.positions[i as usize].map(f64::from)));
    let axis = cap_normal(tris.clone())?;
    let mut center = profile_center(tris.clone(), axis)?;
    let seed = [[1., 0., 0.], [0., 1., 0.]][usize::from(axis[0].abs() >= 0.9)];
    let x = unit(cross(axis, seed))?;
    let y = cross(axis, x);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut tip = 0.0_f64;
    for p in &m.positions {
        let v = sub(p.map(f64::from), center);
        lo = lo.min(dot(v, axis));
        hi = hi.max(dot(v, axis));
        tip = tip.max(dot(v, x).hypot(dot(v, y)));
    }
    let width = hi - lo;
    if tip <= 0. || width > 1.3 * tip || width < 0.001 * tip {
        return None;
    }
    center = add(center, scale(axis, (lo + hi) / 2.));
    let mut radii = [0.; N];
    for t in tris {
        let n = normal(t);
        if dot(n, axis).abs() > 0.45 * length(n) {
            continue;
        }
        let p = t.map(|v| {
            let d = sub(v, center);
            [dot(d, x), dot(d, y)]
        });
        for i in 0..3 {
            edge(&mut radii, p[i], p[(i + 1) % 3], tip);
        }
    }
    let root = radii.iter().copied().fold(tip, f64::min);
    if root < 0.30 * tip {
        return None;
    }
    let teeth = count(&radii, root, tip)?;
    Some(Gear {
        index,
        center,
        axis,
        width,
        root,
        tip,
        teeth,
    })
}
