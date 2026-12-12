//! Classify small details by measured surface contact with rotating parts.
use super::{carried, Wheel};
use crate::{
    collision::{Collider, Posed},
    model::{math::*, Mesh},
};

#[derive(Clone, Copy, PartialEq)]
enum Trim {
    Direct,
    Rim,
    Spoke,
}

fn candidate(w: &Wheel, m: &Mesh) -> Option<Trim> {
    let mut bounds = [(f64::INFINITY, f64::NEG_INFINITY); 3];
    let mut inner = f64::INFINITY;
    let mut outer = 0f64;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &m.positions {
        let d = sub(p.map(f64::from), w.center);
        let t = dot(d, w.axis);
        if t.abs() > 0.83 * w.width {
            return None;
        }
        let r = (dot(d, d) - t * t).max(0.).sqrt() / w.radius;
        lo = lo.min(t);
        hi = hi.max(t);
        inner = inner.min(r);
        outer = outer.max(r);
        for (x, (a, b)) in d.into_iter().zip(&mut bounds) {
            *a = a.min(x);
            *b = b.max(x);
        }
    }
    let span = bounds.map(|(a, b)| b - a);
    let compact = dot(span, span) < (0.105 * w.radius).powi(2);
    let width = lo.abs().max(hi.abs()) / w.width;
    // A small valve sits in the centre plane of the rim. A nearby cap
    // may touch just the valve, with no contact of its own on the rim.
    if compact && width < 0.12 && inner > 0.40 && outer < 0.85 {
        return Some(Trim::Rim);
    }
    // Hubs go through the wheel. Thin details sit on one face.
    if (inner < 0.18 && (0.12..0.40).contains(&outer) && lo < -0.2 * w.width && hi > 0.2 * w.width)
        || (inner > 0.27
            && outer < 0.88
            && outer - inner < 0.24
            && lo * hi > 0.
            && hi - lo < 0.16 * w.width
            && width < 0.65)
    {
        return Some(Trim::Direct);
    }
    // Small details near the hub may be stationary brake hardware. Require
    // both a fitted hub and a rotating radial brace to touch the part.
    (compact && width < 0.48 && inner > 0.20 && outer < 0.40).then_some(Trim::Spoke)
}

fn valid(m: &Mesh) -> bool {
    !m.indices.is_empty() && m.indices.iter().all(|&i| (i as usize) < m.positions.len())
}

fn surfaces(shapes: &[Collider]) -> Vec<Posed<'_>> {
    shapes.iter().map(|c| c.posed(|v| v)).collect()
}

pub(super) fn attach(w: &mut Wheel, ms: &[Mesh], used: &mut [bool]) {
    let candidates: Vec<_> = ms
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .filter_map(|(i, m)| candidate(w, m).map(|kind| (i, kind)))
        .filter(|(i, _)| valid(&ms[*i]))
        .collect();
    if candidates.is_empty() {
        return;
    }
    let rings: Vec<_> = w
        .members
        .iter()
        .map(|&j| &ms[j])
        .filter(|m| valid(m))
        .map(Collider::new)
        .collect();
    let mut spokes = Vec::new();
    if candidates.iter().any(|&(_, k)| k == Trim::Spoke) {
        for (i, m) in ms.iter().enumerate() {
            if used[i] || !carried(w, m) || !valid(m) {
                continue;
            }
            if m.positions.iter().any(|p| {
                let d = sub(p.map(f64::from), w.center);
                dot(d, d) - dot(d, w.axis).powi(2) < (0.45 * w.radius).powi(2)
            }) {
                spokes.push(Collider::new(m));
            }
        }
    }
    let rings = surfaces(&rings);
    let spokes = surfaces(&spokes);
    let gap = 0.003 * w.radius;
    let touches =
        |part: &Posed<'_>, set: &[Posed<'_>]| set.iter().any(|c| c.closest(part, gap).is_some());
    let mut anchors = Vec::new();
    let mut pending = Vec::new();
    for (i, kind) in candidates {
        let piece = Collider::new(&ms[i]);
        let shape = piece.posed(|v| v);
        if touches(&shape, &rings) && (kind != Trim::Spoke || touches(&shape, &spokes)) {
            w.members.push(i);
            used[i] = true;
            if kind == Trim::Rim {
                anchors.push(piece);
            }
        } else if kind == Trim::Rim {
            pending.push((i, piece));
        }
    }
    // Exactly one extra contact hop, independent of input order.
    let anchors = surfaces(&anchors);
    for (i, piece) in pending {
        if touches(&piece.posed(|v| v), &anchors) {
            w.members.push(i);
            used[i] = true;
        }
    }
}
