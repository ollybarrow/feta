//! Plan in printer coordinates (X right, Y back, Z up) and return Feta meshes.
mod pack;
#[cfg(test)]
mod tests;

use super::Settings;
use crate::{
    model::{
        math::{cross, dot, sub, V},
        Mesh,
    },
    session::{MAX_PARTS, MAX_VERTICES},
};
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Clone, Copy)]
struct Pose {
    up: &'static str,
    turn: bool,
    min: V,  // Rotated source minimum in metres, before scaling or placement.
    size: V, // Millimetres on the bed.
    overhang: f64,
    contact: f64,
}

fn rotate([x, y, z]: V, up: &str, turn: bool) -> V {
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

fn poses(meshes: &[&Mesh], opts: &Settings, tol: f64) -> Result<Vec<Pose>, String> {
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

fn transform(mesh: &Mesh, pose: Pose, at: V, scale: f64) -> Result<Mesh, String> {
    let mut out = mesh.clone();
    let orient = |v: [f32; 3]| rotate(v.map(f64::from), pose.up, pose.turn);
    let to_feta = |[u, v, h]: V| [u as f32, h as f32, -v as f32];
    for p in &mut out.positions {
        let d = sub(orient(*p), pose.min);
        *p = to_feta(std::array::from_fn(|i| d[i] * scale + at[i] / 1000.));
        if !p.iter().all(|x| x.is_finite()) {
            return Err(format!(
                "part {:?} exceeds printable coordinate precision",
                mesh.name
            ));
        }
    }
    for n in &mut out.normals {
        *n = to_feta(orient(*n));
    }
    for t in &mut out.tangents {
        let [x, y, z, w] = *t;
        let [x, y, z] = to_feta(orient([x, y, z]));
        *t = [x, y, z, w];
    }
    for tri in out.indices.as_chunks::<3>().0 {
        let [p, q, r] = tri.map(|i| out.positions[i as usize].map(f64::from));
        if cross(sub(q, p), sub(r, p)) == [0.; 3] {
            return Err(format!(
                "part {:?}: triangle collapsed at the requested print scale",
                mesh.name
            ));
        }
    }
    Ok(out)
}

// Verify the final float32 vertices, since rounding can change the bounds
// of thin features or an exact fit. Only indexed vertices reach the slicer.
fn bounds(meshes: &[Mesh]) -> (V, V) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for mesh in meshes {
        for &i in &mesh.indices {
            let [x, y, z] = mesh.positions[i as usize];
            for (k, v) in [x, -z, y].into_iter().enumerate() {
                let mm = 1000. * f64::from(v);
                lo[k] = lo[k].min(mm);
                hi[k] = hi[k].max(mm);
            }
        }
    }
    (lo, hi)
}

fn copy_name(name: &str, copy: usize, used: &mut HashSet<String>) -> String {
    let mut number = copy;
    loop {
        let suffix = format!(" ({number})");
        let mut end = name.len().min(128 - suffix.len());
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        let candidate = format!("{}{suffix}", &name[..end]);
        if used.insert(candidate.clone()) {
            return candidate;
        }
        number += 1;
    }
}

pub(super) fn arrange(
    meshes: &[&Mesh],
    requested: &Settings,
) -> Result<(Vec<Mesh>, Value), String> {
    requested.validate()?;
    let clearance = requested.clearance();
    let opts = &Settings {
        margin_mm: requested.margin_mm + clearance,
        gap_mm: requested.gap_mm + 2. * clearance,
        ..requested.clone()
    };
    if meshes.is_empty() {
        return Err("print layout needs at least one part".into());
    }
    if meshes.len() > MAX_PARTS / opts.copies
        || meshes.iter().map(|m| m.positions.len()).sum::<usize>() > MAX_VERTICES / opts.copies
        || meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 2_000_000 / opts.copies
    {
        return Err("print layout including copies exceeds 512 parts, 1000000 vertices or 2000000 triangles".into());
    }
    if 2. * opts.margin_mm >= opts.bed_mm[0].min(opts.bed_mm[1]) {
        return Err("print margin and adhesion clearance leave no usable bed area".into());
    }
    let tol = opts.bed_mm.into_iter().fold(0., f64::max) * f64::from(f32::EPSILON);
    let per_group = if opts.separate { 1 } else { meshes.len() };
    let groups = meshes
        .chunks(per_group)
        .map(|m| poses(m, opts, tol))
        .collect::<Result<Vec<_>, _>>()?;
    let packed = pack::place(&groups, opts, tol)?;
    let mut used: HashSet<_> = meshes.iter().map(|m| m.name.clone()).collect();
    let mut result = Vec::with_capacity(meshes.len() * opts.copies);
    let mut placements = Vec::new();
    let mut occupied: Vec<(V, V)> = Vec::new();
    let mut low = opts.bed_mm;
    let mut high = [0f64; 3];
    for (index, (pose, at)) in packed.into_iter().enumerate() {
        let copy = index / groups.len() + 1;
        let start = index % groups.len() * per_group;
        let mut names = Vec::new();
        for mesh in &meshes[start..start + per_group] {
            let mut out = transform(mesh, pose, at, opts.scale)?;
            if copy > 1 {
                out.name = copy_name(&out.name, copy, &mut used);
            }
            names.push(out.name.clone());
            result.push(out);
        }
        let (min, max) = bounds(&result[result.len() - per_group..]);
        let tolerance = 2. * tol;
        if min[2].abs() > tolerance
            || (0..3).any(|a| {
                let inset = if a == 2 { 0. } else { opts.margin_mm };
                min[a] < inset - tolerance || max[a] > opts.bed_mm[a] - inset + tolerance
            })
        {
            return Err("placed geometry exceeds the usable build volume".into());
        }
        for &(lo, hi) in &occupied {
            if (0..2).all(|i| (min[i] - hi[i]).max(lo[i] - max[i]) < opts.gap_mm - tolerance) {
                return Err("placed groups violate the requested print gap".into());
            }
        }
        occupied.push((min, max));
        for a in 0..3 {
            low[a] = low[a].min(min[a]);
            high[a] = high[a].max(max[a]);
        }
        placements.push(json!({
            "copy":copy, "parts":names, "up":pose.up, "turn_deg":if pose.turn {90} else {0},
            "bounds_mm":{"min":min,"max":max}, "size_mm":sub(max,min),
            "contact_mm2":pose.contact, "overhang_mm2":pose.overhang
        }));
    }
    Ok((
        result,
        json!({
            "bed_mm":opts.bed_mm,"margin_mm":requested.margin_mm,"gap_mm":requested.gap_mm,
            "clearance_mm":clearance,"effective_margin_mm":opts.margin_mm,"effective_gap_mm":opts.gap_mm,
            "scale":opts.scale,"copies":opts.copies,"separate":opts.separate,
            "orientation":opts.orientation,"overhang_deg":opts.overhang_deg,
            "bounds_mm":{"min":low,"max":high},"placements":placements
        }),
    ))
}
