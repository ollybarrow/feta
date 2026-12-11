use super::{caps, indexed::smooth_normals, math::valid_coord, shapes::Sections, Mesh};

pub(super) fn build(mesh: &mut Mesh, spec: &Sections) -> Result<(), String> {
    if !(2..=1024).contains(&spec.sections.len()) {
        return Err("section_loft needs 2..=1024 sections".into());
    }
    let n = spec.sections[0].len();
    if !(3..=256).contains(&n) {
        return Err("each section needs 3..=256 perimeter points".into());
    }
    mesh.reserve((spec.sections.len() + 2) * n, 6 * spec.sections.len() * n);
    for (i, ring) in spec.sections.iter().enumerate() {
        if ring.len() != n || !ring.iter().flatten().copied().all(valid_coord) {
            return Err(format!(
                "section {i} must have {n} corresponding points within coordinate bounds"
            ));
        }
        for &point in ring {
            mesh.vertex(point, [0.; 3]);
        }
        if i > 0 {
            mesh.connect((i - 1) * n, i * n, n);
        }
    }
    smooth_normals(mesh)?;
    if spec.cap_start {
        caps::append(mesh, &spec.sections[0], true)?;
    }
    if spec.cap_end {
        caps::append(mesh, spec.sections.last().unwrap(), false)?;
    }
    Ok(())
}
