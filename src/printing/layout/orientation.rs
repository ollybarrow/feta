//! Rank rotations that fit the bed by overhang and base contact area.
use super::{Mesh, Pose, Settings, V};
use crate::model::math::{cross, dot, sub};

pub(super) fn rotate([x, y, z]: V, up: &str, turn: bool) -> V {
    let [u, v, h] = match up {
        "+y" => [x, -z, y],
        "-y" => [x, z, -y],
        "+x" => [-y, -z, x],
        "-x" => [y, -z, -x],
        "+z" => [x, y, z],
        "-z" => [x, -y, -z],
        _ => unreachable!("validated direction"),
    };
    if turn {
        [-v, u, h]
    } else {
        [u, v, h]
    }
}

pub(super) fn poses(meshes: &[&Mesh], opts: &Settings, tol: f64) -> Result<Vec<Pose>, String> {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for mesh in meshes {
        if mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.positions.len())
        {
            return Err(format!("part {:?} needs indexed triangles", mesh.name));
        }
        for &i in &mesh.indices {
            let p = mesh.positions[i as usize].map(f64::from);
            for a in 0..3 {
                low[a] = low[a].min(p[a]);
                high[a] = high[a].max(p[a]);
            }
        }
    }
    let mm = 1000. * opts.scale;
    let mut contact = [[0.; 3]; 2];
    let mut overhang = [[0.; 3]; 2];
    // Project downward faces above the configured overhang limit onto each
    // possible bed plane. This approximation ignores support by other parts.
    let limit = (opts.overhang_deg + 1e-6)
        .min(90.)
        .to_radians()
        .sin()
        .powi(2);
    for mesh in meshes {
        for face in mesh.indices.as_chunks::<3>().0 {
            let [p, q, r] = face.map(|i| mesh.positions[i as usize].map(f64::from));
            let n = cross(sub(q, p), sub(r, p));
            let threshold = dot(n, n) * limit;
            for a in 0..3 {
                if n[a] == 0. {
                    continue;
                }
                let side = usize::from(n[a] > 0.);
                let plate = [low[a], high[a]][side];
                let area = n[a].abs() * 0.5 * mm * mm;
                if [p[a], q[a], r[a]].iter().all(|&coord| coord == plate) {
                    contact[side][a] += area;
                } else if n[a] * n[a] > threshold {
                    overhang[side][a] += area;
                }
            }
        }
    }
    let mut result = Vec::new();
    let requested = match opts.orientation.as_str() {
        "keep" => "+y",
        other => other,
    };
    for (axis, directions) in [(1, ["+y", "-y"]), (0, ["+x", "-x"]), (2, ["+z", "-z"])] {
        for (side, up) in directions.into_iter().enumerate() {
            if requested != "auto" && requested != up {
                continue;
            }
            for turn in [false, true] {
                let a = rotate(low, up, turn);
                let b = rotate(high, up, turn);
                let min = std::array::from_fn(|i| a[i].min(b[i]));
                let size = sub(a, b).map(|d| d.abs() * mm);
                if (0..3).all(|i| {
                    let margin = if i == 2 { 0. } else { 2. * opts.margin_mm };
                    size[i] + margin <= opts.bed_mm[i] + tol
                }) {
                    result.push(Pose {
                        frame: None,
                        up,
                        turn,
                        min,
                        size,
                        overhang: overhang[side][axis],
                        contact: contact[side][axis],
                    });
                }
            }
        }
    }
    // Prefer less unsupported area, then a larger base and a shorter print.
    result.sort_by(|a, b| {
        a.overhang
            .total_cmp(&b.overhang)
            .then(b.contact.total_cmp(&a.contact))
            .then(a.size[2].total_cmp(&b.size[2]))
            .then(a.turn.cmp(&b.turn))
    });
    if result.is_empty() {
        let size = sub(high, low).map(|x| x * mm);
        return Err(format!(
            "group starting with {:?} ({:.3} × {:.3} × {:.3} mm in source XYZ) does not fit the bed with the requested orientation and margin",
            meshes[0].name, size[0], size[1], size[2]
        ));
    }
    Ok(result)
}
