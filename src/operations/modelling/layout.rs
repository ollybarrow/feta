use super::*;
use std::array::from_fn;

pub(super) fn arrange(edit: &mut Edit, op: &str, a: &Value) -> Result<()> {
    let middle = center(edit.group);
    match op {
        "scene_place" => {
            let anchor = optional(a, "anchor", [0.5; 3])?;
            if !anchor.iter().all(|n| (0.0..=1.0).contains(n)) {
                return Err("anchor fractions must be in 0..1".into());
            }
            let size = span(edit.group);
            let point = from_fn(|i| edit.group.low[i] + size[i] * anchor[i]);
            edit.shift(sub(arg(a, "target")?, point));
        }
        "scene_mate" => {
            let reference = index(&edit.scene, arg(a, "reference")?)?;
            if edit.selected.contains(&reference) {
                return Err("reference part must remain stationary".into());
            }
            let fixed = edit.bounds[reference];
            let mut offset = sub(center(fixed), middle);
            let k = axis(a)?;
            let clearance = gap(a, "gap")?;
            offset[k] = match arg(a, "side")? {
                "min" => fixed.low[k] - clearance - edit.group.high[k],
                "max" => fixed.high[k] + clearance - edit.group.low[k],
                _ => return Err("side must be min or max".into()),
            };
            edit.shift(offset);
        }
        "scene_align" | "scene_stack" | "scene_distribute" => {
            let k = axis(a)?;
            let selected = &mut edit.selected;
            if op == "scene_distribute" {
                if selected.len() < 3 {
                    return Err("distribute requires at least three parts".into());
                }
                selected.sort_by(|&i, &j| {
                    center(edit.bounds[i])[k].total_cmp(&center(edit.bounds[j])[k])
                });
            }
            let first = center(edit.bounds[selected[0]])[k];
            let last = center(edit.bounds[*selected.last().unwrap()])[k];
            let mut cursor = optional(a, "start", 0.)?;
            let clearance = gap(a, "gap")?;
            for (rank, &i) in selected.iter().enumerate() {
                let b = edit.bounds[i];
                let mut offset = [0.; 3];
                offset[k] = match op {
                    "scene_align" => {
                        let mark = match arg(a, "mark")? {
                            "min" => b.low[k],
                            "center" => center(b)[k],
                            "max" => b.high[k],
                            _ => return Err("mark must be min, center or max".into()),
                        };
                        arg::<f64>(a, "at")? - mark
                    }
                    "scene_stack" => {
                        let start = cursor;
                        cursor += span(b)[k] + clearance;
                        start - b.low[k]
                    }
                    _ => {
                        first + (last - first) * rank as f64 / (selected.len() - 1) as f64
                            - center(b)[k]
                    }
                };
                translate(&mut edit.scene.parts[i], offset);
            }
        }
        "scene_explode" => {
            let pivot = optional(a, "pivot", middle)?;
            let factor = positive(arg(a, "factor")?)?;
            for &i in &edit.selected {
                let offset = scale(sub(center(edit.bounds[i]), pivot), factor - 1.);
                translate(&mut edit.scene.parts[i], offset);
            }
        }
        "scene_snap" => {
            let spacing: V = lengths(arg(a, "spacing")?)?;
            let origin: V = optional(a, "origin", [0.; 3])?;
            for &i in &edit.selected {
                let relative = sub(center(edit.bounds[i]), origin);
                let offset =
                    from_fn(|k| (relative[k] / spacing[k]).round() * spacing[k] - relative[k]);
                translate(&mut edit.scene.parts[i], offset);
            }
        }
        "scene_pack" => pack(edit, a)?,
        "scene_drop" => {
            let mut top = optional(a, "floor", 0.0_f64)?;
            let moving = edit.group;
            for (i, b) in edit.bounds.iter().enumerate() {
                if edit.selected.contains(&i)
                    || [0, 2]
                        .iter()
                        .any(|&k| b.high[k] <= moving.low[k] || b.low[k] >= moving.high[k])
                {
                    continue;
                }
                if b.low[1] < moving.high[1] {
                    top = top.max(b.high[1]);
                }
            }
            if top > moving.low[1] {
                return Err("selection already overlaps a support or the floor".into());
            }
            edit.shift([0., top - moving.low[1], 0.]);
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn pack(edit: &mut Edit, a: &Value) -> Result<()> {
    let [width, depth] = lengths(arg(a, "bed")?)?;
    let origin: V = optional(a, "origin", [0.; 3])?;
    let clearance = gap(a, "gap")?;
    let mut order = edit.selected.clone();
    order.sort_by(|&i, &j| span(edit.bounds[j])[2].total_cmp(&span(edit.bounds[i])[2]));
    let (mut x, mut z, mut row_depth) = (0., 0., 0.0_f64);
    // Source bounds come from float32 positions. Allow one relative ulp
    // when an exact bed dimension is given as a decimal number.
    let fits = |value: f64, limit: f64| value <= limit * (1. + f32::EPSILON as f64);
    for i in order {
        let b = edit.bounds[i];
        let [w, _, d] = span(b);
        if !fits(x + w, width) {
            z += row_depth + clearance;
            x = 0.;
            row_depth = 0.;
        }
        if !fits(w, width) || !fits(z + d, depth) {
            return Err(format!(
                "no shelf space for {:?} on this bed",
                edit.scene.parts[i].name
            )
            .into());
        }
        let offset = sub(add(origin, [x, 0., z]), b.low);
        translate(&mut edit.scene.parts[i], offset);
        x += w + clearance;
        row_depth = row_depth.max(d);
    }
    Ok(())
}
