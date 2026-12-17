use super::{Envelope, Fault, Process, Rules, Session};
use crate::model::{Sections, Shape};
use serde_json::{json, Value};
use std::collections::HashSet;

// Exact linear taper. Retain the lower face datum. Loops wind toward +Y.
fn drafted(center: [f64; 3], size: [f64; 3], inset: f64) -> Shape {
    let [x, y, z] = center;
    let [w, h, d] = size.map(|v| v * 0.5);
    let ring = |a: f64, b: f64, at: f64| {
        vec![
            [x - a, at, z - b],
            [x - a, at, z + b],
            [x + a, at, z + b],
            [x + a, at, z - b],
        ]
    };
    Shape::SectionLoft(Sections {
        sections: vec![ring(w, d, y - h), ring(w - inset, d - inset, y + h)],
        cap_start: true,
        cap_end: true,
        flat_sides: true,
    })
}

pub(in crate::operations::production) fn optimise(
    input: &Session,
    rules: &Rules,
    a: &Value,
) -> Result<Value, Fault> {
    let mut proposed = input.scene();
    let mut locks = HashSet::new();
    for name in a["lockedParts"].as_array().into_iter().flatten() {
        let name = name.as_str().ok_or("lockedParts requires names")?;
        if !locks.insert(name) || !proposed.parts.iter().any(|p| p.name == name) {
            return Err(format!("unknown or repeated locked part {name:?}").into());
        }
    }
    let max_change = a["maxChangeMm"].as_f64().unwrap_or(2.);
    let before = rules.report(input)?;
    let mut changes = Vec::new();
    let mut blocked = Vec::new();
    let mut bounds: Vec<_> = input.meshes().into_iter().map(Envelope::of).collect();
    for (i, part) in proposed.parts.iter_mut().enumerate() {
        if before["parts"][i]["pass"] == true {
            continue;
        }
        if locks.contains(part.name.as_str()) {
            blocked.push(json!({"part":part.name,"reason":"locked"}));
            continue;
        }
        let Shape::Box {
            center: mut c,
            size,
        } = part.shape
        else {
            blocked.push(json!({"part":part.name,"reason":"requires_manual_edit"}));
            continue;
        };
        let mut target = size.map(|v| v.max(rules.wall / 1000.));
        if let Some(gauge) = rules.stock {
            target[1] = gauge / 1000.;
        }
        let inset = if rules.process == Process::InjectionMoulding {
            target[1] * rules.draft.to_radians().tan()
        } else {
            0.
        };
        for dim in [0, 2] {
            target[dim] = target[dim].max(rules.wall / 1000. + 2. * inset);
        }
        let top = [target[0] - 2. * inset, target[1], target[2] - 2. * inset];
        let delta = (0..3)
            .map(|axis| {
                (size[axis] - target[axis])
                    .abs()
                    .max((size[axis] - top[axis]).abs())
            })
            .fold(0., f64::max)
            * 1000.;
        if delta < 1e-9 || delta > max_change + 1e-9 {
            let reason = if delta < 1e-9 {
                "requires_manual_edit"
            } else {
                "change_limit"
            };
            blocked.push(json!({"part":part.name,"reason":reason,"requiredChangeMm":delta}));
            continue;
        }
        c[1] += (target[1] - size[1]) / 2.;
        let next = if inset == 0. {
            Shape::Box {
                center: c,
                size: target,
            }
        } else {
            drafted(c, target, inset)
        };
        let mut candidate = part.clone();
        candidate.shape = next;
        let envelope = Envelope::of(&crate::model::generate(&candidate)?);
        if bounds
            .iter()
            .enumerate()
            .any(|(j, other)| i != j && envelope.overlaps(other))
        {
            blocked.push(json!({"part":part.name,"reason":"overlapping_bounds"}));
            continue;
        }
        bounds[i] = envelope;
        *part = candidate;
        changes.push(json!({"part":part.name,"beforeMm":size.map(|v|v*1000.),
            "baseMm":target.map(|v|v*1000.),"topMm":top.map(|v|v*1000.),"draftInsetMm":inset*1000.}));
    }
    let mut candidate = Session::default();
    candidate.load(proposed)?;
    let mut after = rules.report(&candidate)?;
    // Do not exchange a known issue for a different one, even if the total
    // score improves. Expanding a dimension can create a new blank violation.
    let worsened = after["parts"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .any(|(i, p)| {
            p["issues"].as_array().unwrap().iter().any(|issue| {
                !before["parts"][i]["issues"]
                    .as_array()
                    .unwrap()
                    .contains(issue)
            })
        });
    let accept = !worsened && after["issueCount"].as_u64() < before["issueCount"].as_u64();
    let result = if accept {
        &candidate
    } else {
        if !changes.is_empty() {
            blocked.push(
                json!({"reason":"failed_recheck","attempts":changes,"issues":after["parts"]}),
            );
            changes.clear();
        }
        after = before.clone();
        input
    };
    let scene = result.scene();
    if serde_json::to_vec(&scene)?.len() > crate::protocol::MAX_INPUT - 1024 {
        return Err("optimised scene exceeds the load request limit".into());
    }
    Ok(
        json!({"process":a["process"].as_str().unwrap_or("fdm"),"pass":after["pass"],
        "before":before,"reports":after,"changes":changes,"blocked":blocked,"scene":scene}),
    )
}
