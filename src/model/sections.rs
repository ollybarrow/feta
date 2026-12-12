use super::{caps, indexed::smooth_normals, math::valid_coord, shapes::Sections, Mesh};

// Keep a separate group of four corners on every side panel. The two
// triangles share a diagonal, but adjacent panels have independent normals.
fn flat_band(mesh: &mut Mesh, lo: &[[f64; 3]], hi: &[[f64; 3]]) {
    for j in 0..lo.len() {
        let k = (j + 1) % lo.len();
        let [a, b, c, d] = [lo[j], lo[k], hi[k], hi[j]].map(|p| mesh.vertex(p, [0.; 3]));
        mesh.indices.extend([a, b, c, a, c, d]);
    }
}

pub(super) fn build(mesh: &mut Mesh, spec: &Sections) -> Result<(), String> {
    if !(2..=1024).contains(&spec.sections.len()) {
        return Err("section_loft needs 2..=1024 sections".into());
    }
    let n = spec.sections[0].len();
    if !(3..=256).contains(&n) {
        return Err("each section needs 3..=256 perimeter points".into());
    }
    let rows = spec.sections.len();
    let sides = if spec.flat_sides {
        4 * (rows - 1)
    } else {
        rows
    };
    let vertices = (sides + usize::from(spec.cap_start) + usize::from(spec.cap_end)) * n;
    if vertices > super::indexed::MAX_VERTICES {
        return Err("section_loft exceeds mesh budget".into());
    }
    mesh.reserve(vertices, 6 * rows * n);
    for (i, ring) in spec.sections.iter().enumerate() {
        if ring.len() != n || !ring.iter().flatten().copied().all(valid_coord) {
            return Err(format!(
                "section {i} must have {n} corresponding points within coordinate bounds"
            ));
        }
        if spec.flat_sides {
            if i > 0 {
                flat_band(mesh, &spec.sections[i - 1], ring);
            }
            continue;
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
