//! Gravity seats a vertical panel on fixed headed screws. Keep the panel editable.
mod check;
mod schema;
mod screw;

use super::{
    super::{optional, positive, projection, V},
    arg, candidate, index, plate, Edit, Result, Session,
};
use crate::{glb, inspect::import, model::Mesh, operations::spatial};
pub(in super::super) use schema::descriptor;
use screw::{Fit, Screw};
use serde_json::{json, Value};
use std::collections::HashSet;

fn motion(moving: &[&Mesh], fixed: &[&Mesh], axis: V, approach: f64, fit: Fit) -> Value {
    let selectors = |set: &[&Mesh]| {
        set.iter()
            .map(|p| format!("part:{}", p.name))
            .collect::<Vec<_>>()
    };
    let names = selectors(moving);
    json!({"name":"Hang on screw heads","duration":2,"fps":8,"joints":[
        {"id":"approach","kind":"slider","axis":axis,"ease":"smooth","keys":[[0,approach],[1,0],[2,0]]},
        {"id":"seat","parent":"approach","kind":"slider","axis":[0,1,0],"parts":names,
         "ease":"smooth","keys":[[0,fit.drop],[1,fit.drop],[2,0]]}],
        "checks":[{"kind":"clearance","a":names,"b":selectors(fixed),
        "min":fit.gap,"probe":fit.gap+0.0001}]})
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if args.get("parts").is_none() || edit.selected.len() != 1 {
        return Err("select a single vertical mounting panel".into());
    }
    let panel = edit.selected[0];
    let sources: Vec<&str> = arg(args, "fromParts")?;
    let carry: Vec<&str> = optional(args, "carry", vec![])?;
    if !(1..=16).contains(&sources.len()) || carry.len() > 63 {
        return Err("use 1 to 16 wall screws and at most 63 additional moving parts".into());
    }
    let fit = Fit::parse(args)?;
    let previous = args.get("previous").map(Fit::parse).transpose()?;
    let overlap = positive(arg::<f64>(args, "minOverlapMm")? / 1000.)?;
    let mut seen = HashSet::from([panel]);
    let mut find = |name: &str| -> Result<usize> {
        let i = index(&edit.scene, name)?;
        if !seen.insert(i) {
            return Err("panel, screws and carried parts must be distinct".into());
        }
        Ok(i)
    };
    let mut moving = vec![panel];
    for name in carry {
        moving.push(find(name)?);
    }
    let fixed = sources.into_iter().map(find).collect::<Result<Vec<_>>>()?;
    let originals: Vec<_> = fixed.iter().map(|&i| edit.meshes[i]).collect();
    let hardware = import::glb(&glb::packed(&originals)?)?;
    let screws = fixed
        .iter()
        .map(|&i| {
            let part = &edit.scene.parts[i];
            let packed = hardware
                .meshes
                .iter()
                .find(|m| m.name == part.name)
                .ok_or("missing screw in Packed GLB")?;
            Screw::read(part, packed)
        })
        .collect::<Result<Vec<_>>>()?;
    let (k, sign) = (screws[0].k, screws[0].sign);
    let mut axis = [0.; 3];
    axis[k] = sign;
    let spec = plate(&mut edit.scene.parts[panel].shape, k)?;
    let axes = spec.plane.axes();
    let mid = spec.origin[k] + spec.distance / 2.;
    let mut approach: f64 = 0.;
    for s in &screws {
        if s.k != k || s.sign != sign {
            return Err("all screws must point the same way".into());
        }
        s.cut(spec, fit, previous)?;
        let back = mid * sign - spec.distance.abs() / 2.;
        if s.tip > back + 1e-10 {
            return Err(format!("{:?} does not span the panel", s.name).into());
        }
        approach = approach.max(s.top - back + 0.0035);
    }
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let group = moving
        .iter()
        .chain(&fixed)
        .map(|&i| meshes[i])
        .collect::<Vec<_>>();
    let (carried, anchors) = group.split_at(moving.len());
    if !spatial::inspect(carried[0])["volumeM3"].is_number() {
        return Err("mounting panel must be a closed solid".into());
    }
    let packed = import::glb(&glb::packed(&group)?)?;
    let reopened = group
        .iter()
        .map(|m| {
            packed
                .meshes
                .iter()
                .find(|p| p.name == m.name)
                .ok_or("missing mounted part in Packed GLB")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let (moved, bolts) = reopened.split_at(moving.len());
    let mut slots = vec![];
    for (i, s) in screws.iter().enumerate() {
        let seat = s.center(mid);
        let mut entry = seat;
        entry[1] -= fit.drop;
        let test = check::Path {
            axes,
            entry,
            seat,
            fit,
            overlap,
        };
        let native = test.measure(s, carried, anchors[i])?;
        let decoded = test.measure(s, moved, bolts[i])?;
        slots.push(json!({"screw":s.name,"seatM":seat,"entryM":entry,
            "allowanceMm":s.allowance*1000., "headDiameterMm":s.head*2000.,"shankDiameterMm":s.shaft*2000.,
            "underHeadGapMm":native["underHeadGapMm"],"native":native,"packed":decoded}));
    }
    let report = json!({"panel":meshes[panel].name,"dropMm":fit.drop*1000.,"clearanceMm":fit.gap*1000.,
        "slots":slots,"motion":motion(carried,anchors,axis,approach,fit)});
    Ok((
        json!({"scene":scene,"bakedParts":[],"keyholes":report}),
        checked,
    ))
}
