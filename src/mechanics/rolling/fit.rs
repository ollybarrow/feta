//! Find rotationally symmetric crowns. Only the outside silhouette needs to be circular.
use super::{axes, Wheel};
use crate::model::{math::*, Mesh};

fn span(points: &[[f32; 3]], axis: V) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in points {
        let x = dot(p.map(f64::from), axis);
        lo = lo.min(x);
        hi = hi.max(x);
    }
    ((lo + hi) * 0.5, hi - lo)
}

fn crown(id: usize, m: &Mesh, smallest: f64) -> Option<Wheel> {
    let ps = &m.positions;
    if ps.len() < 8 {
        return None;
    }
    let [u, v, axis] = axes(ps);
    let (x, sx) = span(ps, u);
    if sx < smallest * 1.8 {
        return None;
    }
    let (y, sy) = span(ps, v);
    let (z, width) = span(ps, axis);
    if sx.min(sy) < 0.88 * sx.max(sy) || width > 0.57 * sx || width < 0.001 * sx {
        return None;
    }
    let center = add(add(scale(u, x), scale(v, y)), scale(axis, z));
    let mut radius = 0f64;
    let projected: Vec<_> = ps
        .iter()
        .map(|p| {
            let d = sub(p.map(f64::from), center);
            let (a, b) = (dot(d, u), dot(d, v));
            radius = radius.max((a * a + b * b).sqrt());
            (a, b)
        })
        .collect();
    if !radius.is_finite() || radius < smallest {
        return None;
    }
    // Quantify roundness by the worst gap to a tangent in the axle plane.
    // Testing both sides around the putative centre also catches incomplete arcs.
    let mut quality = 1f64;
    for n in 0..24 {
        let (s, c) = (std::f64::consts::TAU * (n as f64) / 24.).sin_cos();
        let support = projected
            .iter()
            .map(|&(a, b)| a * c + b * s)
            .fold(0., f64::max);
        quality = quality.min(support / radius);
        if quality < 0.92 {
            return None;
        }
    }
    Some(Wheel {
        center,
        axis,
        radius,
        width,
        members: vec![id],
        confidence: quality,
    })
}

fn aligned(a: &Wheel, b: &Wheel) -> bool {
    let d = sub(a.center, b.center);
    let t = dot(d, a.axis);
    let r = a.radius.max(b.radius);
    dot(a.axis, b.axis).abs() > 0.99
        && dot(d, d) - t * t < (0.03 * r).powi(2)
        && t.abs() < 0.5 * (a.width + b.width) + 0.065 * r
        // An end plate sitting outside the tyre is more likely a brake,
        // external housing or fork mount than part of the rolling centre.
        && (b.radius > 0.8*r || t.abs() <= 0.5*a.width)
}

pub(super) fn candidates(ms: &[Mesh], smallest: f64) -> Vec<Wheel> {
    let mut rings: Vec<_> = ms
        .iter()
        .enumerate()
        .filter_map(|(i, m)| crown(i, m, smallest))
        .collect();
    // Start from the widest well-supported crown. Thinner tread rows can
    // increase the rolling radius without shifting the measured tyre centre.
    rings.sort_by(|a, b| (b.radius * b.width).total_cmp(&(a.radius * a.width)));
    let mut groups: Vec<Wheel> = Vec::new();
    for mut c in rings {
        if let Some(old) = groups.iter_mut().find(|g| aligned(g, &c)) {
            if c.radius > old.radius * 1.17 {
                std::mem::swap(old, &mut c);
            }
            old.members.extend(c.members);
            let t = dot(sub(c.center, old.center), old.axis).abs();
            let max = old.radius.max(c.radius);
            if c.radius > 0.8 * max {
                old.width = old.width.max(2. * t + c.width);
            }
            old.radius = max;
        } else if groups.len() < 512 {
            groups.push(c);
        }
    }
    groups.sort_by(|a, b| b.radius.total_cmp(&a.radius));
    groups
}
