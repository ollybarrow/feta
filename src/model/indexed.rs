use super::math::{add, unit, valid_coord};
use super::{shapes::Indexed, Mesh};

pub(super) const MAX_VERTICES: usize = 1_000_000;
pub(super) const MAX_INDICES: usize = 6_000_000;

pub(super) fn smooth_normals(mesh: &mut Mesh) -> Result<(), String> {
    let mut sums = vec![[0.; 3]; mesh.positions.len()];
    for tri in mesh.indices.chunks_exact(3) {
        let face = mesh.face_vector(tri);
        for &i in tri {
            sums[i as usize] = add(sums[i as usize], face);
        }
    }
    for (i, sum) in sums.into_iter().enumerate() {
        mesh.normals[i] = unit(sum)
            .ok_or_else(|| {
                format!("vertex {i} has no net surface normal; check winding and unused vertices")
            })?
            .map(|v| v as f32);
    }
    Ok(())
}

pub(super) fn build(mesh: &mut Mesh, spec: &Indexed) -> Result<(), String> {
    let n = spec.positions.len();
    if !(3..=MAX_VERTICES).contains(&n)
        || !spec.positions.iter().flatten().copied().all(valid_coord)
    {
        return Err(
            "mesh positions must contain 3..=1000000 finite points within coordinate bounds".into(),
        );
    }
    if spec.indices.is_empty() || spec.indices.len() % 3 != 0 || spec.indices.len() > MAX_INDICES {
        return Err("mesh indices must contain triangle triples, up to 6000000 indices".into());
    }
    if let Some(&index) = spec.indices.iter().find(|&&i| i as usize >= n) {
        return Err(format!("mesh index {index} is outside {n} vertices"));
    }
    mesh.positions = spec.positions.iter().map(|v| v.map(|x| x as f32)).collect();
    mesh.indices.clone_from(&spec.indices);
    if let Some(normals) = &spec.normals {
        if normals.len() != n {
            return Err("mesh needs one normal per position".into());
        }
        for &normal in normals {
            mesh.normals
                .push(unit(normal).ok_or("invalid mesh normal")?.map(|x| x as f32));
        }
    } else {
        mesh.normals.resize(n, [0.; 3]);
        smooth_normals(mesh)?;
    }
    if let Some(uv) = &spec.texcoords {
        if uv.len() != n || !uv.iter().flatten().all(|v| v.is_finite()) {
            return Err("mesh needs one finite UV pair per position".into());
        }
        mesh.texcoords.clone_from(uv);
    }
    if let Some(colors) = &spec.colors {
        if colors.len() != n || !colors.iter().flatten().all(|v| (0.0..=1.0).contains(v)) {
            return Err(
                "mesh needs one linear RGBA color per position, each channel within 0..=1".into(),
            );
        }
        mesh.colors.clone_from(colors);
    }
    Ok(())
}
