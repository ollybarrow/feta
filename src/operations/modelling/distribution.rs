//! Equalise the shortest distances between adjacent triangle surfaces. Along
//! an axis with ordered bounds, each gap is nondecreasing and 1-Lipschitz
//! in its own axial space. The sum of those spaces must stay constant.
use super::{axis, candidate, center, optional, translate, Edit, Mesh, Result, Session};
use crate::collision::Collider;
use serde_json::{json, Value};

pub(super) fn surface(args: &Value) -> Result<bool> {
    match optional(args, "spacing", "center")? {
        "center" => Ok(false),
        "surface" => Ok(true),
        _ => Err("spacing must be center or surface".into()),
    }
}

fn surfaces(meshes: &[&Mesh], order: &[usize]) -> Result<Vec<Collider>> {
    let count: usize = order.iter().map(|&i| meshes[i].indices.len() / 3).sum();
    if count > 32_000 {
        return Err("surface distribution supports at most 32000 triangles combined".into());
    }
    Ok(order.iter().map(|&i| Collider::new(meshes[i])).collect())
}

fn measure(
    row: &[Collider],
    axis: usize,
    offsets: &[f64],
    budget: &mut usize,
    initial: Option<&[f64]>,
) -> Result<Vec<f64>> {
    // Bound work even if the BVH cannot prune any face pairs.
    for pair in row.windows(2) {
        let tests = pair[0].face_count() * pair[1].face_count();
        *budget = budget
            .checked_sub(tests)
            .ok_or("surface distribution exceeds search budget")?;
    }
    let posed: Vec<_> = row
        .iter()
        .zip(offsets)
        .map(|(surface, offset)| {
            surface.posed(|mut p| {
                p[axis] += offset / 1000.;
                p
            })
        })
        .collect();
    posed
        .windows(2)
        .enumerate()
        .map(|(i, pair)| {
            let hit = pair[0]
                .closest(&pair[1], f64::INFINITY)
                .ok_or("no measurable surface pair")?;
            // Curved parts can have overlapping boxes yet clearly ordered
            // surfaces. Require a forward gap for these initial neighbours.
            if initial.is_some_and(|spaces| spaces[i] < -1e-6) && hit.b[axis] - hit.a[axis] <= 1e-9
            {
                return Err("overlapping bounds with no forward surface gap".into());
            }
            Ok(hit.distance * 1000.)
        })
        .collect()
}

fn spread(gaps: &[f64]) -> f64 {
    let low = gaps.iter().copied().fold(f64::INFINITY, f64::min);
    gaps.iter().copied().fold(0., f64::max) - low
}

// Take back each measured gap and redistribute the slack equally. Project
// onto nonnegative spaces by freezing entries that would cross a neighbour.
fn redistribute(spaces: &mut [f64], gaps: &[f64], total: f64) {
    let mut costs: Vec<_> = gaps.iter().zip(&*spaces).map(|(d, s)| d - s).collect();
    for (space, cost) in spaces.iter_mut().zip(&costs) {
        *space = -*cost;
    }
    costs.sort_by(f64::total_cmp);
    let mut sum = total;
    let mut level = costs[0];
    for (i, cost) in costs.into_iter().enumerate() {
        if i > 0 && cost >= level {
            break;
        }
        sum += cost;
        level = sum / (i + 1) as f64;
    }
    for space in spaces {
        *space = (*space + level).max(0.);
    }
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let k = axis(args)?;
    let order = &mut edit.selected;
    if args.get("parts").is_none() || !(3..=12).contains(&order.len()) {
        return Err("surface distribution requires 3 to 12 explicit parts".into());
    }
    order.sort_by(|&a, &b| center(edit.bounds[a])[k].total_cmp(&center(edit.bounds[b])[k]));
    let initial: Vec<_> = order
        .windows(2)
        .map(|w| (edit.bounds[w[1]].low[k] - edit.bounds[w[0]].high[k]) * 1000.)
        .collect();
    if initial.iter().sum::<f64>() < -1e-6 {
        return Err("insufficient room for ordered parts between the endpoints".into());
    }
    let row = surfaces(&edit.meshes, order)?;
    let mut budget = 256_000_000;
    let mut offsets = vec![0.; order.len()];
    let before = measure(&row, k, &offsets, &mut budget, Some(&initial))?;
    let mut gaps = before.clone();
    let mut spaces = initial.clone();
    let total = initial.iter().sum::<f64>().max(0.);
    for _ in 0..64 {
        if spread(&gaps) <= 0.0001 && spaces.iter().all(|&s| s >= -1e-6) {
            break;
        }
        redistribute(&mut spaces, &gaps, total);
        // The difference between adjacent offsets is the change in axial
        // space. Keep both endpoints at exactly zero even after rounding.
        let mut changed = false;
        let mut shift = 0.;
        for j in 1..order.len() - 1 {
            shift += spaces[j - 1] - initial[j - 1];
            changed |= (offsets[j] - shift).abs() > 1e-10;
            offsets[j] = shift;
        }
        if !changed {
            break;
        }
        gaps = measure(&row, k, &offsets, &mut budget, None)?;
    }
    if spread(&gaps) > 0.0001 {
        return Err("equal surface gaps did not converge within the fixed endpoints".into());
    }
    for (&i, &distance) in order.iter().zip(&offsets) {
        if distance != 0. {
            let mut offset = [0.; 3];
            offset[k] = distance / 1000.;
            translate(&mut edit.scene.parts[i], offset);
        }
    }
    let (scene, checked) = candidate(edit.scene)?;
    // Always report the regenerated geometry, including float32 rounding.
    let meshes = checked.meshes();
    let rebuilt = surfaces(&meshes, order)?;
    let after = measure(&rebuilt, k, &vec![0.; order.len()], &mut budget, None)?;
    let spread = spread(&after);
    if spread > 0.002 {
        return Err("rebuilt surface gap spread exceeds 0.002 mm".into());
    }
    let names: Vec<_> = order.iter().map(|&i| &meshes[i].name).collect();
    let report = json!({"parts":names,"axis":args["axis"],"beforeMm":before,"afterMm":after,
        "offsetsMm":offsets,"spreadMm":spread});
    Ok((
        json!({"scene":scene,"bakedParts":[],"distribution":report}),
        checked,
    ))
}
