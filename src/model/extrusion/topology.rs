use super::P;
use crate::model::caps::{intersects, turn};

pub(super) fn edges<T: Copy>(ring: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

pub(super) fn area2(ring: &[P]) -> f64 {
    edges(ring).map(|(a, b)| turn(ring[0], a, b)).sum()
}

pub(super) fn orient(ring: &mut Vec<P>, hole: bool) -> Result<(), String> {
    let mut corners = Vec::with_capacity(ring.len());
    for (i, (b, c)) in edges(ring).enumerate() {
        let a = ring[(i + ring.len() - 1) % ring.len()];
        if b == c {
            return Err("profile edge collapsed at mesh precision".into());
        }
        if turn(a, b, c) != 0. {
            corners.push(b);
        } else if (0..2).any(|k| (b[k] - a[k]) * (c[k] - b[k]) < 0.) {
            return Err("profile doubles back on itself".into());
        }
    }
    let area = area2(&corners);
    if area == 0. {
        return Err("profile has zero area or intersects itself".into());
    }
    if hole == (area > 0.) {
        corners.reverse();
    }
    *ring = corners;
    Ok(())
}

pub(super) fn inside(ring: &[P], p: P) -> bool {
    edges(ring)
        .filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && (turn(*a, *b, p) > 0.) == (b[1] > a[1]))
        .count()
        % 2
        == 1
}

fn distance2(p: P, a: P, b: P) -> f64 {
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let [x, y] = [p[0] - a[0], p[1] - a[1]];
    let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - t * dx).powi(2) + (y - t * dy).powi(2)
}

struct Edge {
    ring: usize,
    index: usize,
    a: P,
    b: P,
    min: P,
    max: P,
}

impl Edge {
    fn new(ring: usize, index: usize, (a, b): (P, P)) -> Self {
        let min = [0, 1].map(|k| a[k].min(b[k]));
        let max = [0, 1].map(|k| a[k].max(b[k]));
        Self {
            ring,
            index,
            a,
            b,
            min,
            max,
        }
    }
}

// Validate the exact f32 vertices that the caps and side walls will share.
// Reserve one tolerance on each side of a wall so arcs cannot overlap
// between samples even if their approximating chords never cross.
pub(super) fn validate(rings: &[Vec<P>], tolerance: f64) -> Result<(), String> {
    let mut lines = Vec::new();
    for (i, ring) in rings.iter().enumerate() {
        lines.extend(edges(ring).enumerate().map(|(j, e)| Edge::new(i, j, e)));
    }
    lines.sort_unstable_by(|a, b| a.min[0].total_cmp(&b.min[0]));
    let gap = tolerance * 2.;
    for (i, left) in lines.iter().enumerate() {
        for right in &lines[i + 1..] {
            if right.min[0] > left.max[0] + gap {
                break;
            }
            if right.min[1] > left.max[1] + gap || left.min[1] > right.max[1] + gap {
                continue;
            }
            let same = left.ring == right.ring;
            let steps = left.index.abs_diff(right.index);
            if same && (steps == 1 || steps + 1 == rings[left.ring].len()) {
                continue;
            }
            let [a, b, c, d] = [left.a, left.b, right.a, right.b];
            if intersects(a, b, c, d) {
                return Err("contours must not cross or touch".into());
            }
            if !same
                && [
                    distance2(a, c, d),
                    distance2(b, c, d),
                    distance2(c, a, b),
                    distance2(d, a, b),
                ]
                .into_iter()
                .any(|v| v <= gap * gap)
            {
                return Err(
                    "contours too close for tolerance, reduce tolerance or widen wall".into(),
                );
            }
        }
    }
    for (index, hole) in rings.iter().enumerate().skip(1) {
        if !inside(&rings[0], hole[0]) {
            return Err("hole outside profile".into());
        }
        for other in &rings[1..index] {
            if inside(other, hole[0]) || inside(hole, other[0]) {
                return Err("holes cannot be nested".into());
            }
        }
    }
    Ok(())
}
