use super::math::{
    add, check_segments, circle, cross, dot, scale, sub, unit, valid_coord, valid_length, V,
};
use super::{Mesh, Ring};

pub(crate) fn tangents(rings: &[Ring]) -> Result<Vec<V>, String> {
    if !(2..=1024).contains(&rings.len()) {
        return Err("loft requires 2 through 1024 rings".into());
    }
    let mut directions = Vec::with_capacity(rings.len() - 1);
    for (i, r) in rings.iter().enumerate() {
        if !r.center.into_iter().all(valid_coord)
            || !r.radius.into_iter().all(valid_length)
            || !r.twist.is_finite()
        {
            return Err(format!("ring {i} has invalid center, radii or twist"));
        }
        if i > 0 {
            let d = unit(sub(r.center, rings[i - 1].center))
                .ok_or_else(|| format!("rings {} and {i} must have distinct centers", i - 1))?;
            directions.push(d);
        }
    }
    let mut t = Vec::with_capacity(rings.len());
    t.push(directions[0]);
    for (i, adjacent) in directions.windows(2).enumerate() {
        let (a, b) = (adjacent[0], adjacent[1]);
        if dot(a, b) < -0.999999 {
            return Err(format!("loft reverses direction at ring {}", i + 1));
        }
        t.push(unit(add(a, b)).ok_or("invalid loft tangent")?);
    }
    t.push(directions[directions.len() - 1]);
    Ok(t)
}

pub(crate) fn initial_width(t: V) -> V {
    let seed = if t[0].abs() > 1.0 - 1e-9 {
        [0., 0., 1.]
    } else {
        [1., 0., 0.]
    };
    unit(sub(seed, scale(t, dot(t, seed)))).unwrap()
}

// Parallel transport by the shortest rotation between adjacent tangents.
pub(crate) fn transport(u: V, prev: V, next: V) -> Option<V> {
    let c = dot(prev, next);
    if c < -0.999999 {
        return None;
    }
    let k = cross(prev, next);
    let w = cross(k, u);
    let rotated = add(add(u, w), scale(cross(k, w), 1.0 / (1.0 + c)));
    unit(sub(rotated, scale(next, dot(rotated, next))))
}

fn cap(m: &mut Mesh, start: usize, center: V, normal: V, n: usize, bottom: bool) {
    let origin = m.vertex(center, normal);
    for j in 0..n {
        m.vertex(m.positions[start + j].map(f64::from), normal);
    }
    for j in 0..n {
        let a = origin + 1 + j as u32;
        let b = origin + 1 + ((j + 1) % n) as u32;
        m.indices.extend(if bottom {
            [origin, b, a]
        } else {
            [origin, a, b]
        });
    }
}

fn twist_radians(degrees: f64) -> f64 {
    // Keep extreme angles bounded. At a half turn, IEEE remainder selects the
    // even quotient, matching the existing format's sign for 180-degree ties.
    let residue = degrees % 720.0;
    (residue - (residue / 360.0).round_ties_even() * 360.0) * std::f64::consts::PI / 180.0
}

pub(super) fn sweep(m: &mut Mesh, rings: &[Ring], n: usize) -> Result<(), String> {
    check_segments(n)?;
    let tangents = tangents(rings)?;
    let count = n * rings.len();
    m.reserve(count + 2 * (n + 1), 6 * count);
    let angles = circle(n);
    let mut u = initial_width(tangents[0]);
    for (i, (r, &t)) in rings.iter().zip(&tangents).enumerate() {
        if i > 0 {
            u = transport(u, tangents[i - 1], t)
                .ok_or_else(|| format!("loft frame reverses at ring {i}"))?;
        }
        let v = cross(t, u);
        let (s, c) = twist_radians(r.twist).sin_cos();
        let width = scale(add(scale(u, c), scale(v, s)), r.radius[0]);
        let height = scale(sub(scale(v, c), scale(u, s)), r.radius[1]);
        for &[x, y] in &angles {
            m.vertex(
                add(r.center, add(scale(width, x), scale(height, y))),
                [0.; 3],
            );
        }
        if i > 0 {
            m.connect((i - 1) * n, i * n, n);
        }
    }
    let mut sums = vec![[0.; 3]; count];
    for tri in m.indices.as_chunks::<3>().0 {
        let face = m.face_vector(tri);
        for &index in tri {
            let sum = &mut sums[index as usize];
            *sum = add(*sum, face);
        }
    }
    for (i, sum) in sums.into_iter().enumerate() {
        let normal = unit(sum)
            .ok_or_else(|| format!("loft side collapsed at ring {} vertex {}", i / n, i % n))?;
        m.normals[i] = normal.map(|x| x as f32);
    }
    // Split the vertex normals at each cap to maintain the hard rim.
    let last = rings.len() - 1;
    cap(m, 0, rings[0].center, scale(tangents[0], -1.), n, true);
    cap(m, last * n, rings[last].center, tangents[last], n, false);
    Ok(())
}
