use super::{Diagnostics, Request, EMPTY};
use crate::model::Mesh;
use serde_json::{json, Value};
use std::cmp::Reverse;

pub(super) fn ranked(
    meshes: &[&Mesh],
    iter: impl Iterator<Item = (usize, usize)>,
    limit: usize,
) -> Vec<Value> {
    let mut hits: Vec<_> = iter.filter(|&(_, n)| n > 0).collect();
    hits.sort_unstable_by_key(|&(id, n)| (Reverse(n), id));
    hits.into_iter()
        .take(limit)
        .map(|(id, n)| json!({"name":meshes[id].name,"pixels":n}))
        .collect()
}

// A box centroid can land in a hole or on a foreground cover. Offer an
// actual surface pixel near the box centre for an agent's next pick.
struct Footprint {
    bounds: [usize; 4],
    pick: Option<[usize; 2]>,
    distance: usize,
}

fn footprints(d: &Diagnostics) -> Vec<Footprint> {
    let r = &d.raster;
    let mut parts: Vec<_> = r
        .visible
        .iter()
        .map(|_| Footprint {
            bounds: [r.size, r.size, 0, 0],
            pick: None,
            distance: usize::MAX,
        })
        .collect();
    for (i, &id) in r.pixels.iter().enumerate() {
        if id != EMPTY {
            let (x, y) = (i % r.size, i / r.size);
            let [left, top, right, bottom] = &mut parts[id].bounds;
            *left = (*left).min(x);
            *top = (*top).min(y);
            *right = (*right).max(x + 1);
            *bottom = (*bottom).max(y + 1);
        }
    }
    for (i, &id) in r.pixels.iter().enumerate() {
        if id != EMPTY {
            let (x, y) = (i % r.size, i / r.size);
            let part = &mut parts[id];
            let [l, t, right, b] = part.bounds;
            let distance =
                (2 * x + 1).abs_diff(l + right).pow(2) + (2 * y + 1).abs_diff(t + b).pow(2);
            if distance < part.distance {
                part.distance = distance;
                part.pick = Some([x, y]);
            }
        }
    }
    parts
}

pub(super) fn report(meshes: &[&Mesh], d: &Diagnostics, req: &Request) -> Value {
    let r = &d.raster;
    let mut parts = Vec::new();
    let mut issues = Vec::new();
    let mut pass = true;
    let min_fraction = req.min_visible_fraction.unwrap_or(0.15);
    let min_pixels = req.min_visible_pixels.unwrap_or(4);
    let total: usize = r.visible.iter().sum();
    if total == 0 {
        pass = false;
        issues.push(json!({"kind":"empty_view","severity":"error",
            "guidance":"Refit the camera or choose a view with a larger projection."}));
    }
    for (id, footprint) in footprints(d).into_iter().enumerate() {
        let mesh = meshes[id];
        let visible = r.visible[id];
        let projected = r.projected[id];
        let fraction = visible as f64 / projected.max(1) as f64;
        let required = req.required_parts.contains(&mesh.name);
        let blockers = ranked(meshes, d.blockers[id].iter().copied(), 8);
        let [l, t, right, b] = footprint.bounds;
        let bounds = footprint.pick.map(|_| [l, t, right - l, b - t]);
        let issue = if d.clipped[id] {
            Some((
                "clipped",
                "Refit the camera before judging visibility. The part extends beyond this frame.",
            ))
        } else if projected == 0 {
            Some(("unsampled","Increase resolution, zoom in or choose a different view. No pixel centre sampled this part."))
        } else if visible == 0 {
            Some((
                "occluded",
                "Check the foreground parts and inspect the opposite view before moving anything.",
            ))
        } else if fraction < min_fraction {
            Some((
                "partly_occluded",
                "Inspect the foreground parts and check the intended overlap or offset.",
            ))
        } else if visible < min_pixels {
            Some((
                "too_small",
                "Zoom in on the part or increase the image size to resolve this detail.",
            ))
        } else {
            None
        };
        if let Some((kind, guidance)) = issue {
            let failure = required || d.clipped[id];
            pass &= !failure;
            issues.push(
                json!({"kind":kind,"part":mesh.name,"bounds":d.projected_bounds[id],
                "severity":if failure {"error"} else {"advisory"}, "guidance":guidance,
                "primaryBlocker":blockers.first()}),
            );
        }
        parts.push(
            json!({"name":mesh.name, "required":required, "clipped":d.clipped[id],
            "visiblePixels":visible,"projectedPixels":projected,"visibleFraction":fraction,
            "visibleBounds":bounds,"projectedBounds":d.projected_bounds[id],"pick":footprint.pick,
            "blockerCount":d.blockers[id].len(),"blockers":blockers}),
        );
    }
    json!({"pass":pass,"issues":issues,"parts":parts,"visiblePixels":total,
        "minVisiblePixels":min_pixels,"minVisibleFraction":min_fraction,"clipped":r.clipped})
}
