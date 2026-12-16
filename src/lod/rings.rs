//! Regular circular grids with split UV seams. Keep every profile's angular
//! columns in sync so a coarse fin still has the same silhouette on both sides.
use crate::model::Mesh;

fn cell(a: usize, stride: usize, reverse: bool) -> [u32; 6] {
    let (b, c) = if reverse { (stride, 1) } else { (1, stride) };
    let d = a + stride + 1;
    [a, a + b, d, d, a + c, a].map(|i| i as u32)
}

type Point = [f32; 3];
fn delta(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: Point, b: Point) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn length(a: Point) -> f32 {
    dot(a, a).sqrt()
}

// Require the same circular basis on every row. Merely matching the ends
// doesn't establish that the grid represents a surface of revolution.
fn angular_step(rows: &[&[Point]], n: usize, tol: f32) -> Option<usize> {
    let center = |row: &[Point]| std::array::from_fn(|k| (row[0][k] + row[n / 2][k]) * 0.5);
    let origin = center(rows[0]);
    let unit = |col| {
        let v = delta(rows[0][col], origin);
        v.map(|x| x / length(v))
    };
    let (x, y) = (unit(0), unit(n / 4));
    if dot(x, y).abs() > 0.0002 {
        return None;
    }
    let basis: Vec<Point> = (0..=n)
        .map(|j| {
            let (s, c) = (std::f32::consts::TAU * j as f32 / n as f32).sin_cos();
            std::array::from_fn(|k| c * x[k] + s * y[k])
        })
        .collect();
    let mut outer = 0f32;
    for row in rows {
        let mid = center(row);
        let r = length(delta(row[0], mid));
        let offset = delta(mid, origin);
        if row[0] != row[n] || r < 1e-5 || dot(x, offset).abs().max(dot(y, offset).abs()) > 1e-5 {
            return None;
        }
        for (&p, &b) in row.iter().zip(&basis) {
            let err = length(delta(delta(p, mid), b.map(|v| v * r)));
            if !err.is_finite() || err > r * 0.0002 {
                return None;
            }
        }
        outer = outer.max(r);
    }
    let mut step = 1;
    while n.is_multiple_of(8 * step) && n / (step * 2) >= 8 {
        if outer * (1. - (std::f32::consts::TAU * step as f32 / n as f32).cos()) > tol {
            break;
        }
        step *= 2;
    }
    Some(step)
}

// Short bevels join a tall side to a lip. Snap the side to the lip, keeping
// separate normals, color, and UV samples on the two faces of the crease.
fn profile(rows: &[&[Point]], tol: f32) -> Vec<usize> {
    let mut mapped: Vec<_> = (0..rows.len()).collect();
    for i in 1..rows.len() - 2 {
        if mapped[i - 1] == i || mapped[i] != i {
            continue;
        }
        let edge = |j: usize| delta(rows[j + 1][0], rows[j][0]);
        let (left, bevel, right) = (edge(i - 1), edge(i), edge(i + 1));
        let d = length(bevel);
        if d <= 0. || d > tol * 0.7 || dot(left, bevel) < 0. || dot(right, bevel) < 0. {
            continue;
        }
        if length(left) > 4. * d && length(right) > 1.2 * d && length(right) < 3. * d {
            mapped[i] = i + 1;
        } else if length(right) > 4. * d && length(left) > 1.2 * d && length(left) < 3. * d {
            mapped[i + 1] = i;
        }
    }
    mapped
}

pub(super) fn sample(high: &Mesh, tolerance: f32) -> Option<Mesh> {
    let len = high.positions.len();
    if !tolerance.is_finite()
        || tolerance <= 0.
        || len > u32::MAX as usize
        || high.normals.len() != len
        || [high.texcoords.len(), high.colors.len(), high.tangents.len()]
            .iter()
            .any(|&k| k != 0 && k != len)
    {
        return None;
    }
    let mut low = Mesh {
        name: high.name.clone(),
        color: high.color,
        surface: high.surface.clone(),
        ..Default::default()
    };
    let mut indices = high.indices.as_slice();
    let mut base = 0;
    while !indices.is_empty() {
        let first = indices.first_chunk::<6>()?;
        let reverse = first[1] > first[4];
        let w = (first[1].max(first[4]) as usize).checked_sub(base)?;
        if w < 9 || !(w - 1).is_multiple_of(4) || w > (len - base) / 2 {
            return None;
        }
        let span = 6 * (w - 1);
        let mut count = 1;
        while let Some(strip) = indices.get(..span) {
            let start = base + (count - 1) * w;
            if !strip
                .as_chunks::<6>()
                .0
                .iter()
                .enumerate()
                .all(|(j, q)| *q == cell(start + j, w, reverse))
            {
                break;
            }
            count += 1;
            indices = &indices[span..];
        }
        if count < 2 || count > (len - base) / w {
            return None;
        }
        let rows: Vec<_> = high.positions[base..base + count * w]
            .chunks_exact(w)
            .collect();
        let step = angular_step(&rows, w - 1, tolerance)?;
        let map = profile(&rows, tolerance);
        let stride = (w - 1) / step + 1;
        for (i, &station) in map.iter().enumerate() {
            let start = low.positions.len();
            for j in (0..w).step_by(step) {
                let k = base + i * w + j;
                low.positions.push(rows[station][j]);
                low.normals.push(high.normals[k]);
                low.colors.extend(high.colors.get(k));
                low.texcoords.extend(high.texcoords.get(k));
                low.tangents.extend(high.tangents.get(k));
            }
            if i > 0 && map[i - 1] != station {
                let prev = rows[map[i - 1]];
                if prev.iter().zip(rows[station]).any(|(p, q)| p == q) {
                    return None;
                }
                for j in 0..stride - 1 {
                    let a = start - stride + j;
                    low.indices.extend(cell(a, stride, reverse));
                }
            }
        }
        base += count * w;
    }
    (base == len && low.indices.len() < high.indices.len()).then_some(low)
}

#[test]
fn keeps_the_uv_seam_and_requires_complete_round_grids() {
    let mut m = Mesh::default();
    for y in [0., 1.] {
        for j in 0..=16 {
            let (s, c) = (std::f32::consts::TAU * (j % 16) as f32 / 16.).sin_cos();
            m.positions.push([c, y, s]);
            m.normals.push([c, 0., s]);
            m.texcoords.push([j as f32 / 16., y]);
        }
    }
    m.indices = (0..16).flat_map(|i| cell(i, 17, true)).collect();
    assert!(sample(&m, 0.01).is_none());
    let low = sample(&m, 0.1).unwrap();
    assert_eq!(low.indices.len(), 48);
    assert_eq!(low.positions[0], low.positions[8]);
    assert_eq!(low.texcoords[8], [1., 0.]);
    m.positions[3][0] += 0.15;
    assert!(sample(&m, 0.1).is_none());
    m.positions[3][0] -= 0.15;
    m.indices.pop();
    assert!(sample(&m, 0.1).is_none());
}

#[test]
fn bevels_leave_both_lip_stations() {
    let x = [0., 0., 0.5, 2.3, 2.8, 2.8];
    let y = [0., 20., 21., 21., 20., 0.];
    let points: [Point; 6] = std::array::from_fn(|i| [x[i], y[i], 0.]);
    let rows = points.each_ref().map(std::slice::from_ref);
    assert_eq!(profile(&rows, 2.), [0, 2, 2, 3, 3, 5]);
    assert_eq!(profile(&rows, 0.1), [0, 1, 2, 3, 4, 5]);
}
