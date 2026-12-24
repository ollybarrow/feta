//! Transfer a named mounting pattern into the target's native sketch.
mod verify;
use super::{arg, candidate, index, optional, Edit, Result, Session, V};
use crate::{
    model::{Contour, Lathe, Plane, ProfileExtrusion, Shape},
    operations::tool,
};
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX: usize = 32;

pub(super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_transfer_holes",
        "Project circular through holes from named profile extrusions or straight annular sleeves onto one box or profile extrusion. All axes must be parallel to the target normal. Add up to 32 new holes, preserve existing cuts, check native and Packed walls within 0.05 mm. Return an editable scene without changing the session.",
        json!({"scene":scene,"parts":{"type":"array","items":name,"minItems":1,"maxItems":1},
            "fromParts":{"type":"array","minItems":1,"maxItems":MAX,"uniqueItems":true,"items":name,
                "description":"Reference parts in the current scene. Uses every circular bore in each."},
            "radialClearanceMm":{"type":"number","minimum":0,"default":0,
                "description":"Nominal increase in radius in millimetres, applied to every bore."}}),
        &["parts","fromParts"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Bracket","parts":[
            {"name":"Sleeve","shape":{"type":"lathe","axis":[0,0,1],"closed":true,
                "profile":[[0,0.002],[0,0.005],[0.01,0.005],[0.01,0.002]]}},
            {"name":"Plate","shape":{"type":"box","center":[0,0,-0.002],"size":[0.06,0.04,0.004]}}
        ]},"parts":["Plate"],"fromParts":["Sleeve"],"radialClearanceMm":0.2
    }]);
    d
}

struct Bore {
    source: String,
    center: V,
    diameter: f64,
}

// Only a simple annular section proves a straight bore over the full sleeve.
fn sleeve(spec: &Lathe) -> Result<(V, V, f64)> {
    let p = &spec.profile;
    if !spec.closed || p.len() != 4 {
        return Err("expected a closed rectangular sleeve profile".into());
    }
    let mut radius = f64::INFINITY;
    for (i, &[z, r]) in p.iter().enumerate() {
        let [next_z, next_r] = p[(i + 1) % 4];
        if r <= 0. || (z == next_z) == (r == next_r) {
            return Err("expected a straight annular sleeve".into());
        }
        radius = radius.min(r);
    }
    Ok((spec.origin, spec.axis, radius * 2.))
}

fn normal(axis: V) -> Result<usize> {
    let mut nz = axis.iter().enumerate().filter(|(_, x)| **x != 0.);
    let k = nz.next().ok_or("missing bore axis")?.0;
    if nz.next().is_some() {
        return Err("tilted bore cannot form a perpendicular through cut".into());
    }
    Ok(k)
}

fn pattern(edit: &Edit<'_>, target: usize, args: &Value) -> Result<(usize, Vec<Bore>)> {
    let names: Vec<&str> = arg(args, "fromParts")?;
    if !(1..=MAX).contains(&names.len()) {
        return Err("provide 1 to 32 reference parts".into());
    }
    let mut seen = HashSet::from([target]);
    let mut holes = Vec::new();
    let mut k = None;
    for name in names {
        let i = index(&edit.scene, name)?;
        if !seen.insert(i) {
            return Err("reference parts must be distinct from each other and the target".into());
        }
        let refs = match &edit.scene.parts[i].shape {
            Shape::ProfileExtrusion(s) => s.bores().collect::<Vec<_>>(),
            Shape::Lathe(s) => vec![sleeve(s)?],
            _ => return Err(format!("{name:?} has no supported reference profile").into()),
        };
        if refs.is_empty() || holes.len() + refs.len() > MAX {
            return Err("each source needs a circular bore, with at most 32 in total".into());
        }
        for (center, axis, diameter) in refs {
            let w = normal(axis)?;
            if k.replace(w).is_some_and(|a| a != w) {
                return Err("mounting axes must be parallel".into());
            }
            holes.push(Bore {
                source: name.to_owned(),
                center,
                diameter,
            });
        }
    }
    Ok((k.ok_or("no reference axes")?, holes))
}

fn plate(shape: &mut Shape, k: usize) -> Result<&mut ProfileExtrusion> {
    if let Shape::Box { center, size } = shape {
        let plane = [Plane::Yz, Plane::Xz, Plane::Xy][k];
        let [u, v, _] = plane.axes();
        let mut origin = *center;
        origin[k] -= size[k] / 2.;
        *shape = Shape::ProfileExtrusion(ProfileExtrusion {
            plane,
            origin,
            distance: size[k],
            tolerance: 0.00001,
            holes: vec![],
            profile: Contour::Rectangle {
                center: [0.; 2],
                size: [size[u], size[v]],
                radius: 0.,
            },
        });
    }
    match shape {
        Shape::ProfileExtrusion(s) if s.plane.axes()[2] == k => Ok(s),
        _ => Err("target must be a box or a profile normal to the reference bores".into()),
    }
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if edit.selected.len() != 1 || args.get("parts").is_none() {
        return Err("select one target plate".into());
    }
    let extra: f64 = optional(args, "radialClearanceMm", 0.)?;
    if !extra.is_finite() || extra < 0. {
        return Err("radialClearanceMm must be finite and nonnegative".into());
    }
    let i = edit.selected[0];
    let (k, mut bores) = pattern(&edit, i, args)?;
    let spec = plate(&mut edit.scene.parts[i].shape, k)?;
    let axes = spec.plane.axes();
    let [u, v, _] = axes;
    let depth = spec.distance;
    for bore in &mut bores {
        bore.center[k] = spec.origin[k] + depth / 2.;
        spec.holes.push(Contour::Circle {
            center: [
                bore.center[u] - spec.origin[u],
                bore.center[v] - spec.origin[v],
            ],
            radius: bore.diameter / 2. + extra / 1000.,
        });
    }
    let (scene, checked) = candidate(edit.scene)?;
    let report = verify::measure(checked.meshes()[i], &bores, axes, depth, extra)?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"holeTransfer":report}),
        checked,
    ))
}
