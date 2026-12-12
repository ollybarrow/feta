//! Average each sample over a full revolution. A Packed mesh rounds the
//! copies independently, so repeating just one copy can double the error.
use crate::model::{math::*, Mesh};

pub(super) fn refine(
    seed: &mut Mesh,
    body: &Mesh,
    copies: &[Vec<u32>],
    origin: V,
    axis: V,
    step: f64,
    slots: &[usize],
) {
    // Keep a fixed comparison budget for unusually large seeds.
    if seed.positions.len().saturating_mul(body.indices.len()) > 30_000_000 {
        return;
    }
    let local: Vec<_> = seed
        .positions
        .iter()
        .map(|p| sub(p.map(f64::from), origin))
        .collect();
    let mut sums = local.clone();
    for (piece, &slot) in copies.iter().zip(slots).skip(1) {
        let (s, c) = (-(slot as f64) * step).sin_cos();
        let mut ids = piece.clone();
        ids.sort_unstable();
        ids.dedup();
        let points: Vec<_> = ids
            .into_iter()
            .map(|i| {
                let p = sub(body.positions[i as usize].map(f64::from), origin);
                add(
                    add(scale(p, c), scale(cross(axis, p), s)),
                    scale(axis, dot(axis, p) * (1. - c)),
                )
            })
            .collect();
        for (&p, sum) in local.iter().zip(&mut sums) {
            let mut best = f64::INFINITY;
            let mut nearest = p;
            for &v in &points {
                let delta = sub(v, p);
                let d = dot(delta, delta);
                if d < best {
                    best = d;
                    nearest = v;
                }
            }
            *sum = add(*sum, nearest);
        }
    }
    for (p, sum) in seed.positions.iter_mut().zip(sums) {
        *p = add(origin, scale(sum, 1. / copies.len() as f64)).map(|v| v as f32);
    }
}
