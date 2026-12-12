//! A lathe has a fixed azimuth seam. Its U direction disambiguates the
//! axis sign, and V=0 identifies the first station of a closed profile.
use super::fit;
use crate::model::{generate, math::*, Lathe, Mesh, Part, Shape};

pub(in crate::reverse) fn aligned(m: &Mesh, limit: f64) -> Option<Shape> {
    if m.texcoords.len() != m.positions.len()
        || m.normals.len() != m.positions.len()
        || !m.colors.is_empty()
        || !m.texcoords.iter().flatten().all(|x| x.is_finite())
        || !limit.is_finite()
        || limit < 0.
    {
        return None;
    }
    let Shape::Lathe(mut lathe) = fit(m)? else {
        return None;
    };
    let mut order: Vec<usize> = (0..m.positions.len()).collect();
    order.sort_unstable_by(|&a, &b| {
        let [s, t] = m.texcoords[a];
        let [u, v] = m.texcoords[b];
        t.total_cmp(&v).then_with(|| s.total_cmp(&u))
    });
    orient(m, &order, &mut lathe)?;
    let p = Part {
        name: "fit".into(),
        shape: Shape::Lathe(lathe),
        color: None,
        material: None,
    };
    let rebuilt = generate(&p).ok()?;
    if validate(m, &order, &rebuilt, limit) {
        Some(p.shape)
    } else {
        None
    }
}

fn orient(m: &Mesh, order: &[usize], t: &mut Lathe) -> Option<()> {
    let n = t.segments;
    let mut sign = 0f64;
    let point = |i: usize| sub(m.positions[i].map(f64::from), t.origin);
    for ids in order.chunk_by(|&a, &b| m.texcoords[a][1] == m.texcoords[b][1]) {
        if ids.len() == n + 1 {
            let (a, b) = (point(ids[0]), point(ids[n / 4]));
            sign += dot(cross(a, b), t.axis);
        } else if ids.len() != n {
            return None;
        }
    }
    if sign == 0. {
        return None;
    }
    if sign < 0. {
        t.axis = scale(t.axis, -1.);
        t.profile.reverse();
        for p in &mut t.profile {
            p[0] = -p[0];
        }
    }
    if t.closed {
        let d = point(order[0]);
        let z = dot(d, t.axis);
        let h = sub(d, scale(t.axis, z));
        let r = dot(h, h).sqrt();
        let dist = |p: [f64; 2]| (z - p[0]).hypot(r - p[1]);
        let i = (0..t.profile.len())
            .min_by(|&a, &b| dist(t.profile[a]).total_cmp(&dist(t.profile[b])))?;
        t.profile.rotate_left(i);
    }
    Some(())
}

fn validate(m: &Mesh, order: &[usize], rebuilt: &Mesh, limit: f64) -> bool {
    if m.positions.len() != rebuilt.positions.len() || m.indices.len() != rebuilt.indices.len() {
        return false;
    }
    let mut ids = vec![0u32; order.len()];
    for (j, &i) in order.iter().enumerate() {
        ids[i] = j as u32;
        let d = sub(
            m.positions[i].map(f64::from),
            rebuilt.positions[j].map(f64::from),
        );
        let shading = dot(
            m.normals[i].map(f64::from),
            rebuilt.normals[j].map(f64::from),
        );
        let [a, b] = m.texcoords[i];
        let [x, y] = rebuilt.texcoords[j];
        // U allows one 16-bit UV step. V also reflects the error in
        // cumulative profile length. Limit it to half a texel at 2048 px.
        if dot(d, d) > limit * limit
            || shading < 0.995
            || (a - x).abs() > 1. / 65535.
            || (b - y).abs() > 1. / 4096.
        {
            return false;
        }
    }
    // Different diagonals interpolate UVs differently inside the same quad.
    triangles(m, |i| ids[i as usize]) == triangles(rebuilt, |i| i)
}

fn triangles(m: &Mesh, map: impl Fn(u32) -> u32) -> Vec<[u32; 3]> {
    let mut faces: Vec<_> = m
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&t| {
            let [a, b, c] = t.map(&map);
            [a, b, c].min([b, c, a]).min([c, a, b])
        })
        .collect();
    faces.sort_unstable();
    faces
}
