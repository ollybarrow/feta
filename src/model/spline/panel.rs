//! Preserve the interpolated face and build its backing along the inward normals.
use super::{tessellate, Mesh, SplineSurface};
use crate::model::{
    indexed::{MAX_INDICES, MAX_VERTICES},
    math::{cross, dot, scale, sub, unit, valid_coord, valid_length, V},
};

pub(in crate::model) fn build(
    mesh: &mut Mesh,
    surface: &SplineSurface,
    thickness: f64,
) -> Result<(), String> {
    if !valid_length(thickness) {
        return Err("spline_panel requires a positive thickness up to 1e9 metres".into());
    }
    let width = tessellate(mesh, surface)?;
    let n = mesh.positions.len();
    let height = n / width;
    let rim = 2 * (width + height - 2);
    let indices = mesh.indices.len();
    if 2 * n + 4 * rim > MAX_VERTICES || 2 * indices + 6 * rim > MAX_INDICES {
        return Err("spline_panel exceeds mesh budget".into());
    }
    mesh.reserve(n + 4 * rim, indices + 6 * rim);
    for i in 0..n {
        let p = mesh.positions[i].map(f64::from);
        let outward = mesh.normals[i].map(f64::from);
        let back = sub(p, scale(outward, thickness)).map(|x| x as f32);
        let delta = sub(p, back.map(f64::from));
        let error = sub(delta, scale(outward, thickness));
        if !back.map(f64::from).into_iter().all(valid_coord)
            || dot(error, error).sqrt() > thickness * 0.001
        {
            return Err("panel offset exceeds coordinate range or float32 precision".into());
        }
        mesh.positions.push(back);
        mesh.normals.push(mesh.normals[i].map(|x| -x));
        mesh.texcoords.push(mesh.texcoords[i]);
    }
    for i in (0..indices).step_by(3) {
        let [a, b, c] = [i, i + 1, i + 2].map(|j| mesh.indices[j]);
        let back = [a, b, c].map(|j| j + n as u32);
        if !regular(mesh, [a, b, c], back) {
            return Err(
                "panel offset folds or collapses, reduce thickness or reverse the offset".into(),
            );
        }
        mesh.indices.extend([back[0], back[2], back[1]]);
    }

    // Follow the directed boundary of the first face. The four runs have
    // independent UV coordinates and hard edges where they meet the skins.
    for (start, step, count, descending) in [
        (0, 1, width - 1, false),
        (width - 1, width, height - 1, false),
        (n - 1, 1, width - 1, true),
        (n - width, width, height - 1, true),
    ] {
        let at = |i: usize| {
            if descending {
                start - i * step
            } else {
                start + i * step
            }
        };
        for i in 0..count {
            let ends = if surface.flip { [i + 1, i] } else { [i, i + 1] };
            let [a, b] = ends.map(at);
            edge(mesh, a, b, n, ends.map(|j| j as f32 / count as f32))?;
        }
    }
    Ok(())
}

// The oriented area through a linear extrusion is quadratic. Requiring
// all three Bernstein coefficients to be positive rules out a hidden
// collapse even if the final triangle has flipped twice.
fn regular(mesh: &Mesh, front: [u32; 3], back: [u32; 3]) -> bool {
    let edges = |tri: [u32; 3]| {
        let [a, b, c] = tri.map(|i| mesh.positions[i as usize].map(f64::from));
        [sub(b, a), sub(c, a)]
    };
    let [u, v] = edges(front);
    let [s, t] = edges(back);
    // tessellate has already checked the front coefficient.
    let end = cross(s, t);
    let mixed = crate::model::math::add(cross(s, v), cross(u, t));
    front.into_iter().all(|i| {
        let normal = mesh.normals[i as usize].map(f64::from);
        dot(end, normal) > 0. && dot(mixed, normal) > 0.
    })
}

fn edge(mesh: &mut Mesh, a: usize, b: usize, n: usize, u: [f32; 2]) -> Result<(), String> {
    let points = [a, b, a + n, b + n].map(|j| mesh.positions[j].map(f64::from));
    let [p, q, r, s] = points;
    let normal =
        |a: V, b: V, c: V| unit(cross(sub(b, a), sub(c, a))).ok_or("collapsed panel boundary");
    let first = normal(q, p, r)?;
    let second = normal(q, r, s)?;
    if dot(first, second) <= 0. {
        return Err("folded panel boundary".into());
    }
    let start = mesh.positions.len() as u32;
    for (j, point) in points.into_iter().enumerate() {
        mesh.vertex(point, if j < 2 { first } else { second });
        mesh.texcoords.push([u[j % 2], (j / 2) as f32]);
    }
    mesh.indices.extend([1, 0, 2, 1, 2, 3].map(|x| start + x));
    Ok(())
}
