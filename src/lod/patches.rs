//! Small raised rectangular patches with a folded skirt on each side.
//! All decisions are local distances and survive radial instancing.
use crate::model::Mesh;
type P = [f32; 3];
fn sub(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: P, b: P) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn norm(a: P) -> f32 {
    dot(a, a).sqrt()
}

fn cell(a: usize, w: usize, reverse: bool) -> [u32; 6] {
    let (b, c) = if reverse { (w, 1) } else { (1, w) };
    let d = a + w + 1;
    [a, a + b, d, d, a + c, a].map(|i| i as u32)
}

// Maximum chord error along every row of the crown.
fn bend(p: &[P], n: usize, stride: usize, across: usize, count: usize) -> (f32, usize) {
    let mut peak = (0., n / 2);
    for j in 1..count - 1 {
        let a = stride + j * across;
        let d = sub(p[a + (n - 3) * stride], p[a]);
        for i in 2..n - 2 {
            let q = sub(p[a + (i - 1) * stride], p[a]);
            let t = (dot(q, d) / dot(d, d)).clamp(0., 1.);
            let err = norm(sub(q, d.map(|v| v * t)));
            if !err.is_finite() {
                return (f32::INFINITY, i);
            }
            if err > peak.0 {
                peak = (err, i);
            }
        }
    }
    peak
}

fn add(m: &Mesh, b: usize, [w, h]: [usize; 2], rev: bool, tol: f32, low: &mut Mesh) -> Option<()> {
    let mut u = bend(&m.positions[b..], w, 1, w, h);
    let mut v = bend(&m.positions[b..], h, w, 1, w);
    let flip = u.0 > v.0;
    let (nx, ny, x, y) = if flip {
        std::mem::swap(&mut u, &mut v);
        (h, w, w, 1)
    } else {
        (w, h, 1, w)
    };
    if u.0 > tol || v.0 > 2. * tol {
        return None;
    }
    let a = b + x + y;
    let (dx, dy) = ((nx - 3) * x, (ny - 3) * y);
    let corners = [a, a + dx, a + dx + dy, a + dy];
    let side = [-(y as isize), x as isize, y as isize, -(x as isize)];
    let p = &m.positions;
    let mut point = |i: usize, loc: usize| {
        low.positions.push(p[loc]);
        low.normals.push(m.normals[i]);
        low.texcoords.extend(m.texcoords.get(i));
        low.tangents.extend(m.tangents.get(i));
        low.positions.len() as u32 - 1
    };
    let [a, b, c, d] = corners.map(|k| point(k, k));
    let mut tri = |i, j, k| {
        low.indices
            .extend(if rev ^ flip { [i, k, j] } else { [i, j, k] })
    };
    // A strong bend needs a full crest line. A shallow dome uses a fan.
    let mut split = [None; 4];
    if v.0 > tol {
        let i = corners[0] + (v.1 - 1) * y;
        let j = corners[1] + (v.1 - 1) * y;
        let (l, r) = (point(i, i), point(j, j));
        tri(a, b, r);
        tri(r, l, a);
        tri(l, r, c);
        tri(c, d, l);
        split[1] = Some(r);
        split[3] = Some(l);
    } else {
        let i = corners[0] + (v.1 - 1) * y + (u.1 - 1) * x;
        let mid = point(i, i);
        tri(a, b, mid);
        tri(b, c, mid);
        tri(c, d, mid);
        tri(d, a, mid);
    }
    let mut down = None;
    for j in 0..4 {
        let k = (j + 1) % 4;
        let outer = |i: usize, e: usize| corners[i].checked_add_signed(side[e]);
        let lo = outer(j, j)?;
        let hi = outer(k, j)?;
        let mate = outer(j, (j + 3) % 4)?;
        let edge = sub(p[lo], p[corners[j]]);
        // Reject flat charts, open corners and inconsistent folds.
        if norm(sub(p[lo], p[mate])) > tol * 0.1
            || norm(edge) < 1e-6
            || dot(edge, down.unwrap_or(edge)) <= 0.
        {
            return None;
        }
        down = Some(edge);
        // Co-locate the two bottom corners while retaining split UVs.
        let left = lo.checked_add_signed(side[(j + 3) % 4])?;
        let right = hi.checked_add_signed(side[k])?;
        if norm(sub(sub(p[left], p[lo]), edge)) > tol * 0.2 {
            return None;
        }
        let (l, r) = (point(lo, left), point(hi, right));
        let (i, t) = (a + j as u32, a + k as u32);
        if let Some(s) = split[j] {
            tri(t, s, r);
            tri(r, s, l);
            tri(s, i, l);
        } else {
            tri(t, i, l);
            tri(l, r, t);
        }
    }
    Some(())
}

pub(super) fn sample(high: &Mesh, tol: f32) -> Option<Mesh> {
    let n = high.positions.len();
    if !tol.is_finite()
        || tol <= 0.
        || high.normals.len() != n
        || !high.colors.is_empty()
        || [high.texcoords.len(), high.tangents.len()]
            .iter()
            .any(|&k| k != 0 && k != n)
    {
        return None;
    }
    let mut low = Mesh {
        name: high.name.clone(),
        color: high.color,
        surface: high.surface.clone(),
        ..Default::default()
    };
    let mut input = high.indices.as_slice();
    let mut base = 0;
    while !input.is_empty() {
        let first = input.first_chunk::<6>()?;
        let reverse = first[1] > first[4];
        let w = (first[1].max(first[4]) as usize).checked_sub(base)?;
        if !(5..=32).contains(&w) {
            return None;
        }
        let span = 6 * (w - 1);
        let mut h = 1;
        while let Some(strip) = input.get(..span) {
            let start = base + (h - 1) * w;
            if !strip
                .as_chunks::<6>()
                .0
                .iter()
                .enumerate()
                .all(|(j, q)| *q == cell(start + j, w, reverse))
            {
                break;
            }
            h += 1;
            input = &input[span..];
        }
        if !(5..=32).contains(&h) || base + h * w > n {
            return None;
        }
        add(high, base, [w, h], reverse, tol, &mut low)?;
        base += w * h;
    }
    (base == n && low.indices.len() < high.indices.len()).then_some(low)
}

#[test]
fn retains_both_folds_and_rejects_an_open_edge() {
    let mut m = Mesh::default();
    for j in 0usize..5 {
        for i in 0usize..5 {
            let q = |v: usize| v.clamp(1, 3);
            let depth = i.abs_diff(q(i)) + j.abs_diff(q(j));
            m.positions
                .push([q(i) as f32, q(j) as f32, -(depth as f32)]);
            m.normals.push([0., 0., 1.]);
            if i < 4 && j < 4 {
                m.indices.extend(cell(j * 5 + i, 5, false));
            }
        }
    }
    let low = sample(&m, 0.1).unwrap();
    assert_eq!(low.indices.len(), 36);
    m.positions[1][0] += 0.2;
    assert!(sample(&m, 0.1).is_none());
}
