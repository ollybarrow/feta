use super::{area, Loop, Point, Result};

fn distance2([x, y]: Point, [a, b]: Point, [u, v]: Point) -> f64 {
    let (dx, dy) = (u - a, v - b);
    let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - a - t * dx).powi(2) + (y - b - t * dy).powi(2)
}

pub(super) fn simplify(p: &[Point], tolerance: f64, budget: &mut usize) -> Result<Loop> {
    if tolerance == 0. || p.len() <= 4 {
        return Ok(p.to_vec());
    }
    // Preserve extrema so the calibrated bounding dimensions cannot drift.
    let mut keep = vec![false; p.len()];
    for k in 0..2 {
        let mut lo = 0;
        let mut hi = 0;
        for i in 1..p.len() {
            if p[i][k] < p[lo][k] {
                lo = i
            }
            if p[i][k] > p[hi][k] {
                hi = i
            }
        }
        keep[lo] = true;
        keep[hi] = true;
    }
    let mut start = 0;
    keep[0] = true;
    let mut stack = Vec::new();
    for (i, &anchor) in keep.iter().enumerate().skip(1) {
        if anchor {
            stack.push((start, i));
            start = i;
        }
    }
    stack.push((start, p.len()));
    while let Some((a, b)) = stack.pop() {
        *budget = budget
            .checked_sub(b - a)
            .ok_or("contour reduction budget exceeded")?;
        let mut best = None;
        let mut worst = tolerance * tolerance;
        for i in a + 1..b {
            let d = distance2(p[i], p[a], p[b % p.len()]);
            if d > worst {
                worst = d;
                best = Some(i)
            }
        }
        if let Some(split) = best {
            keep[split] = true;
            stack.extend([(a, split), (split, b)]);
        }
    }
    let path: Vec<_> = p
        .iter()
        .zip(keep)
        .filter_map(|(&p, k)| k.then_some(p))
        .collect();
    if path.len() < 3 || area(&path) * area(p) <= 0. {
        return Err("simplification collapsed a loop, reduce simplifyPx".into());
    }
    Ok(path)
}
