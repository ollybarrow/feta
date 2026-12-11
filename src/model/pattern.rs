use super::indexed::{MAX_INDICES, MAX_VERTICES};
use super::math::{add, cross, dot, scale, sub, unit, valid_coord, V};
use super::{generate_shape_into, shapes::Pattern, Mesh};

fn rotate(v: V, axis: V, sin: f64, cos: f64) -> V {
    add(
        add(scale(v, cos), scale(cross(axis, v), sin)),
        scale(axis, dot(axis, v) * (1.0 - cos)),
    )
}

pub(super) fn build(mesh: &mut Mesh, spec: &Pattern, depth: usize) -> Result<(), String> {
    if !(1..=256).contains(&spec.count) || depth >= 8 {
        return Err("radial_pattern requires 1..=256 copies and at most 8 nested patterns".into());
    }
    let axis = unit(spec.axis).ok_or("radial_pattern axis must be finite and nonzero")?;
    if !spec.origin.into_iter().all(valid_coord) {
        return Err("invalid radial_pattern origin".into());
    }
    generate_shape_into(mesh, &spec.shape, depth + 1)?;
    let n = mesh.positions.len();
    let index_count = mesh.indices.len();
    if n > MAX_VERTICES / spec.count || index_count > MAX_INDICES / spec.count {
        return Err("radial_pattern exceeds mesh budget".into());
    }
    mesh.reserve(n * (spec.count - 1), index_count * (spec.count - 1));
    for copy in 1..spec.count {
        let (sin, cos) = (std::f64::consts::TAU * copy as f64 / spec.count as f64).sin_cos();
        for i in 0..n {
            let point = sub(mesh.positions[i].map(f64::from), spec.origin);
            let position = add(spec.origin, rotate(point, axis, sin, cos));
            let normal = rotate(mesh.normals[i].map(f64::from), axis, sin, cos);
            mesh.vertex(position, normal);
        }
        let offset = (n * copy) as u32;
        for i in 0..index_count {
            mesh.indices.push(mesh.indices[i] + offset);
        }
        if !mesh.texcoords.is_empty() {
            mesh.texcoords.extend_from_within(..n);
        }
        if !mesh.colors.is_empty() {
            mesh.colors.extend_from_within(..n);
        }
    }
    Ok(())
}
