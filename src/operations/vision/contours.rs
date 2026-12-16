//! Trace directed pixel boundary edges. The outer loop is clockwise on screen,
//! the cutouts are counterclockwise. Validate again after reducing the path.
use super::{mask::Mask, Result};
use std::collections::BTreeMap;

pub(super) type Point = [f64; 2];
type Loop = Vec<Point>;

pub(super) struct Profile {
    pub outer: Loop,
    pub holes: Vec<Loop>,
    pub bounds: [f64; 4],
    pub ignored: usize,
    pub area: f64,
}

fn pairs(p: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

fn area(p: &[Point]) -> f64 {
    pairs(p).map(|([x, y], [u, v])| x * v - y * u).sum::<f64>() * 0.5
}

fn orient([x, y]: Point, [u, v]: Point, [px, py]: Point) -> f64 {
    (u - x) * (py - y) - (v - y) * (px - x)
}

fn contains(p: &[Point], [x, y]: Point) -> bool {
    pairs(p)
        .filter(|&([a, b], [c, d])| (b > y) != (d > y) && a + (y - b) * (c - a) / (d - b) > x)
        .count()
        % 2
        == 1
}

fn loops(mask: &Mask) -> Result<Vec<Loop>> {
    let (w, h) = (mask.width, mask.height);
    let stride = w + 1;
    let mut edges = BTreeMap::new();
    let mut edge = |a: usize, b: usize| -> Result<()> {
        if edges.len() >= 32_768 {
            return Err("more than 32768 boundary edges, crop or reduce image resolution".into());
        }
        if edges.insert(a, b).is_some() {
            return Err(
                "contours touch at a corner, separate strokes or adjust the threshold".into(),
            );
        }
        Ok(())
    };
    for (i, &inside) in mask.bits.iter().enumerate() {
        if !inside {
            continue;
        }
        let x = i % w;
        let y = i / w;
        let a = i + y;
        let b = a + 1;
        let c = b + stride;
        let d = a + stride;
        if y == 0 || !mask.bits[i - w] {
            edge(a, b)?;
        }
        if x == w - 1 || !mask.bits[i + 1] {
            edge(b, c)?;
        }
        if y == h - 1 || !mask.bits[i + w] {
            edge(c, d)?;
        }
        if x == 0 || !mask.bits[i - 1] {
            edge(d, a)?;
        }
    }
    let mut rings = Vec::new();
    while let Some((start, mut next)) = edges.pop_first() {
        if rings.len() >= 256 {
            return Err("too many contours, isolate the part and remove noise".into());
        }
        let point = |index: usize| [(index % stride) as f64, (index / stride) as f64];
        let mut ring = vec![point(start)];
        while next != start {
            let current = next;
            next = edges.remove(&current).ok_or("open contour")?;
            let p = point(current);
            if orient(*ring.last().unwrap(), p, point(next)) != 0. {
                ring.push(p);
            }
        }
        rings.push(ring);
    }
    Ok(rings)
}

fn distance2([x, y]: Point, [a, b]: Point, [u, v]: Point) -> f64 {
    let (dx, dy) = (u - a, v - b);
    let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - a - t * dx).powi(2) + (y - b - t * dy).powi(2)
}

fn simplify(p: &[Point], tolerance: f64, budget: &mut usize) -> Result<Loop> {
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

fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    for k in 0..2 {
        if a[k].max(b[k]) < c[k].min(d[k]) || c[k].max(d[k]) < a[k].min(b[k]) {
            return false;
        }
    }
    orient(a, b, c) * orient(a, b, d) <= 0. && orient(c, d, a) * orient(c, d, b) <= 0.
}

fn check_simple(rings: &[Loop]) -> Result<()> {
    if rings.iter().any(|p| p.len() > 1024) || rings.iter().map(Vec::len).sum::<usize>() > 2048 {
        return Err(
            "profile exceeds 1024 points per loop or 2048 in total, increase simplifyPx".into(),
        );
    }
    for (i, ring) in rings.iter().enumerate() {
        for (j, (a, b)) in pairs(ring).enumerate() {
            for (k, (c, d)) in pairs(ring).enumerate().skip(j + 2) {
                if !(j == 0 && k == ring.len() - 1) && intersects(a, b, c, d) {
                    return Err("self-intersecting outline, reduce simplifyPx".into());
                }
            }
            for prev in &rings[..i] {
                if pairs(prev).any(|(c, d)| intersects(a, b, c, d)) {
                    return Err("cutouts touch or intersect another loop, reduce simplifyPx".into());
                }
            }
        }
        if i > 0
            && (!contains(&rings[0], ring[0])
                || rings[1..i]
                    .iter()
                    .any(|p| contains(p, ring[0]) || contains(ring, p[0])))
        {
            return Err("cutouts must lie inside the outline without nesting".into());
        }
    }
    Ok(())
}

pub(super) fn trace(mask: &Mask, outline: bool, tolerance: f64) -> Result<Profile> {
    let mut rings = loops(mask)?;
    // Sort by unsigned area with winding retained via the ring coordinates.
    rings.sort_by_cached_key(|p| std::cmp::Reverse((2. * area(p).abs()) as usize));
    let outer = rings.first().ok_or("no silhouette found")?;
    let mut lower = [f64::INFINITY; 2];
    let mut upper = [0_f64; 2];
    for point in outer {
        for k in 0..2 {
            lower[k] = lower[k].min(point[k]);
            upper[k] = upper[k].max(point[k]);
        }
    }
    let mut budget = 4_000_000;
    let mut selected = vec![simplify(outer, tolerance, &mut budget)?];
    let mut ignored = 0;
    if outline
        && !rings[1..]
            .iter()
            .any(|p| area(p) < 0. && contains(outer, p[0]))
    {
        return Err("expected a closed ink outline, close gaps or use solid mode".into());
    }
    for ring in &rings[1..] {
        if !contains(outer, ring[0]) {
            ignored += 1;
            continue;
        }
        if (area(ring) > 0.) == outline {
            if selected.len() >= 33 {
                return Err("at most 32 cutouts per projection".into());
            }
            if outline
                && !rings[1..]
                    .iter()
                    .any(|p| area(p) < 0. && contains(ring, p[0]))
            {
                return Err("each cutout needs a closed ink outline".into());
            }
            selected.push(simplify(ring, tolerance, &mut budget)?);
        } else if !outline {
            ignored += 1;
        }
    }
    check_simple(&selected)?;
    let outer = selected.remove(0);
    let net = area(&outer) - selected.iter().map(|p| area(p).abs()).sum::<f64>();
    Ok(Profile {
        outer,
        holes: selected,
        bounds: [lower[0], lower[1], upper[0], upper[1]],
        ignored,
        area: net,
    })
}
