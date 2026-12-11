use super::math::{add, check_segments, cross, scale, unit, valid_coord, V};
use super::{shapes::Lathe, Mesh};

fn direction(a: [f64; 2], b: [f64; 2]) -> Result<[f64; 2], String> {
    let (z, r) = (b[0] - a[0], b[1] - a[1]);
    let len = z.hypot(r);
    if len == 0. {
        return Err("adjacent lathe profile points coincide".into());
    }
    Ok([z / len, r / len])
}

fn tangent(spec: &Lathe, i: usize) -> Result<[f64; 2], String> {
    let p = &spec.profile;
    let n = p.len();
    let prev = (i + n - 1) % n;
    let next = (i + 1) % n;
    if !spec.closed && i == 0 {
        return direction(p[i], p[next]);
    }
    if !spec.closed && i + 1 == n {
        return direction(p[prev], p[i]);
    }
    let a = direction(p[prev], p[i])?;
    let b = direction(p[i], p[next])?;
    let t = [a[0] + b[0], a[1] + b[1]];
    let len = t[0].hypot(t[1]);
    if len < 1e-10 {
        return Err(format!(
            "lathe profile doubles back on itself at station {i}"
        ));
    }
    Ok(t.map(|x| x / len))
}

fn frame(axis: V) -> (V, V) {
    let seed = if axis[0].abs() < 0.9 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    let v = unit(cross(axis, seed)).unwrap();
    (cross(v, axis), v)
}

pub(super) fn build(mesh: &mut Mesh, spec: &Lathe) -> Result<(), String> {
    let n = spec.segments;
    let p = &spec.profile;
    let axis = unit(spec.axis).ok_or("lathe axis must be nonzero and finite")?;
    check_segments(n)?;
    let min_stations = if spec.closed { 3 } else { 2 };
    if !spec.origin.into_iter().all(valid_coord) || !(min_stations..=1024).contains(&p.len()) {
        return Err(
            "invalid lathe origin or profile length (2..=1024, at least 3 if closed)".into(),
        );
    }
    let rows = p.len() + usize::from(spec.closed);
    let mut distance = vec![0.0; rows];
    for i in 0..rows {
        let [station, radius] = p[i % p.len()];
        if !valid_coord(station) || !(0.0..=1e9).contains(&radius) {
            return Err("invalid lathe station/radius".into());
        }
        if radius == 0. && (spec.closed || (i != 0 && i + 1 != rows)) {
            return Err("only open lathe endpoints may touch the axis".into());
        }
        if i > 0 {
            let [z, r] = p[i - 1];
            if r == 0. && radius == 0. {
                return Err("adjacent lathe poles do not form a surface".into());
            }
            distance[i] = distance[i - 1] + (station - z).hypot(radius - r);
        }
    }
    let total = distance[rows - 1];
    let (u, v) = frame(axis);
    let stride = n + 1;
    mesh.reserve(rows * stride, (rows - 1) * n * 6);
    let mut starts = Vec::with_capacity(rows);
    for (i, length) in distance.iter().enumerate() {
        let row = i % p.len();
        let [station, radius] = p[row];
        let [dz, dr] = tangent(spec, row)?;
        let center = add(spec.origin, scale(axis, station));
        let pole = radius == 0.;
        starts.push(mesh.positions.len());
        for j in 0..if pole { n } else { stride } {
            let fraction = (j as f64 + if pole { 0.5 } else { 0.0 }) / n as f64;
            let angle = if j == n {
                0.
            } else {
                std::f64::consts::TAU * fraction
            };
            let (s, c) = angle.sin_cos();
            let radial = add(scale(u, c), scale(v, s));
            let normal = if pole {
                scale(axis, -dr.signum())
            } else {
                add(scale(radial, dz), scale(axis, -dr))
            };
            mesh.vertex(add(center, scale(radial, radius)), normal);
            mesh.texcoords
                .push([fraction as f32, (length / total) as f32]);
        }
        if i == 0 {
            continue;
        }
        let previous_pole = p[i - 1][1] == 0.;
        for j in 0..n {
            let a = (starts[i - 1] + j) as u32;
            let d = (starts[i] + j) as u32;
            if !previous_pole {
                mesh.indices
                    .extend([a, a + 1, if pole { d } else { d + 1 }]);
            }
            if !pole {
                mesh.indices.extend([a, d + 1, d]);
            }
        }
    }
    Ok(())
}
