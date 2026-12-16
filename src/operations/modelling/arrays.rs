use super::*;
use crate::{
    model::math::{cross, unit},
    session::MAX_VERTICES,
};
use geometry::{direction, Linear};

#[derive(Clone, Copy)]
pub(super) enum Placement {
    Shift(V),
    Linear(Linear),
}

pub(super) fn copies(edit: &mut Edit, changes: &[Placement], prefix: Option<&str>) -> Result<()> {
    let count = changes.len();
    if edit.scene.parts.len() + edit.selected.len() * count > MAX_PARTS {
        return Err(format!("scene limit is {MAX_PARTS} parts").into());
    }
    let original: usize = edit.meshes.iter().map(|m| m.positions.len()).sum();
    let extra: usize = edit
        .selected
        .iter()
        .map(|&i| edit.meshes[i].positions.len())
        .sum();
    if original + count * extra > MAX_VERTICES {
        return Err(format!("scene limit is {MAX_VERTICES} vertices").into());
    }
    let mut bytes = encoded_size(&edit.scene)?;
    for (row, &change) in changes.iter().enumerate() {
        for &i in &edit.selected {
            let mut p = edit.scene.parts[i].clone();
            p.name = match prefix {
                Some(prefix) => format!("{prefix}{}", p.name),
                None => format!("{}_{}", p.name, row + 2),
            };
            if !valid_name(&p.name) || edit.scene.parts.iter().any(|q| q.name == p.name) {
                return Err(format!("invalid or duplicate generated name {:?}", p.name).into());
            }
            match change {
                Placement::Linear(affine) => {
                    affine.apply(&mut p, edit.meshes[i], &mut edit.baked)?
                }
                Placement::Shift(v) => translate(&mut p, v),
            }
            bytes += encoded_size(&p)? + 1;
            if bytes > MAX_BYTES {
                return Err("copies exceed load request byte limit".into());
            }
            edit.scene.parts.push(p);
        }
    }
    Ok(())
}

fn count(a: &Value, key: &str) -> Result<usize> {
    let n = arg(a, key)?;
    if !(2..=MAX_PARTS).contains(&n) {
        return Err(format!("{key} must be in 2..={MAX_PARTS}").into());
    }
    Ok(n)
}

pub(super) fn repeat(edit: &mut Edit, op: &str, a: &Value) -> Result<()> {
    use Placement::Shift;
    let mut changes = Vec::new();
    match op {
        "scene_clone" => {
            let offset = optional(a, "offset", [0.; 3])?;
            return copies(edit, &[Shift(offset)], Some(name(a, "prefix")?));
        }
        "scene_linear_array" => {
            let step: V = arg(a, "step")?;
            unit(step).ok_or("step must be nonzero")?;
            for i in 1..count(a, "count")? {
                changes.push(Shift(scale(step, i as f64)));
            }
        }
        "scene_radial_array" => {
            let n = count(a, "count")?;
            let pivot = arg(a, "pivot")?;
            let axis = direction(a)?;
            for i in 1..n {
                changes.push(Placement::Linear(Linear::rotation(
                    pivot,
                    axis,
                    360. * i as f64 / n as f64,
                )));
            }
        }
        "scene_grid_array" => {
            let rows = count(a, "rows")?;
            let cols = count(a, "columns")?;
            if rows * cols > MAX_PARTS {
                return Err("grid exceeds part limit".into());
            }
            let row = arg(a, "rowStep")?;
            let col = arg(a, "columnStep")?;
            unit(cross(row, col)).ok_or("grid steps must be independent")?;
            for i in 1..rows * cols {
                changes.push(Shift(add(
                    scale(row, (i / cols) as f64),
                    scale(col, (i % cols) as f64),
                )));
            }
        }
        "scene_path_array" => {
            let points: Vec<V> = arg(a, "points")?;
            if !(2..=MAX_PARTS).contains(&points.len()) {
                return Err("expected 2..512 path points".into());
            }
            let n = count(a, "count")?;
            let origin = center(edit.group);
            for target in sample_path(&points, n)?.into_iter().skip(1) {
                changes.push(Shift(sub(target, origin)));
            }
            copies(edit, &changes, None)?;
            edit.shift(sub(points[0], origin));
            return Ok(());
        }
        _ => unreachable!(),
    }
    copies(edit, &changes, None)
}

fn sample_path(points: &[V], n: usize) -> Result<Vec<V>> {
    let mut distances = vec![0.];
    let mut total = 0.;
    for pair in points.windows(2) {
        let [x, y, z] = sub(pair[1], pair[0]);
        let next = total + x.hypot(y).hypot(z);
        if !next.is_finite() || next <= total {
            return Err("path segments need finite positive lengths".into());
        }
        total = next;
        distances.push(total);
    }
    let mut out = vec![points[0]];
    let mut edge = 0;
    for i in 1..n - 1 {
        let d = total * (i as f64 / (n - 1) as f64);
        while distances[edge + 1] < d {
            edge += 1;
        }
        let t = (d - distances[edge]) / (distances[edge + 1] - distances[edge]);
        out.push(add(
            points[edge],
            scale(sub(points[edge + 1], points[edge]), t),
        ));
    }
    out.push(*points.last().unwrap());
    Ok(out)
}
