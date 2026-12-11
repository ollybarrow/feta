use super::math::{add, check_segments, circle, unit, valid_coord, valid_length, V};
use super::Mesh;

fn dimensions(center: V, lengths: V, half: f64) -> Result<(), String> {
    for (&c, &length) in center.iter().zip(&lengths) {
        if !valid_coord(c) || !valid_length(length) {
            return Err("invalid center or dimensions".into());
        }
        if (c + length * half) as f32 == (c - length * half) as f32 {
            return Err("dimension collapsed at float32 precision".into());
        }
    }
    Ok(())
}

pub(super) fn make_box(m: &mut Mesh, center: V, size: V) -> Result<(), String> {
    dimensions(center, size, 0.5)?;
    m.reserve(24, 36);
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for sign in [-1.0, 1.0] {
            let start = m.positions.len() as u32;
            let mut normal = [0.0; 3];
            normal[axis] = sign;
            for [x, y] in [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]] {
                let mut p = center;
                p[axis] += sign * size[axis] / 2.0;
                p[u] += x * size[u] / 2.0;
                p[v] += sign * y * size[v] / 2.0;
                m.vertex(p, normal);
            }
            m.indices
                .extend([start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
    Ok(())
}

pub(super) fn ellipsoid(m: &mut Mesh, c: V, r: V, n: usize) -> Result<(), String> {
    check_segments(n)?;
    dimensions(c, r, 1.0)?;
    let latitudes = n.div_ceil(2);
    let sides = n * (latitudes - 1);
    m.reserve(2 + sides, 6 * sides);
    let circle = circle(n);
    let bottom = m.vertex(add(c, [0., -r[1], 0.]), [0., -1., 0.]);
    for lat in 1..latitudes {
        let angle = std::f64::consts::PI * (lat as f64 / latitudes as f64 - 0.5);
        let (y, radius) = angle.sin_cos();
        for &[cx, sz] in &circle {
            let (x, z) = (radius * cx, -radius * sz);
            let normal =
                unit([x / r[0], y / r[1], z / r[2]]).ok_or("degenerate ellipsoid normal")?;
            m.vertex(add(c, [x * r[0], y * r[1], z * r[2]]), normal);
        }
        if lat > 1 {
            let start = 1 + (lat - 1) * n;
            m.connect(start - n, start, n);
        }
    }
    let top = m.vertex(add(c, [0., r[1], 0.]), [0., 1., 0.]);
    let last = top - n as u32;
    for j in 0..n {
        let (a, b) = (j as u32, ((j + 1) % n) as u32);
        m.indices
            .extend([bottom, 1 + b, 1 + a, last + a, last + b, top]);
    }
    Ok(())
}
