//! Find independent small rigid corrections in a fixed assembly. Protect
//! the gap in both native coordinates and the actual delivery profile.
mod pairs;

use super::{add, arg, candidate, positive, scale, sub, translate, Edit, Mesh, Result, Session, V};
use crate::{glb, inspect::import, operations::tool};
use pairs::{Budget, Model, Pose};
use serde_json::{json, Value};

pub(super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_fit_clearance",
        "Resolve contact or insufficient clearance. Try bounded translations of each selected part in order along six world directions. Check every neighbour in native geometry and reopened Packed GLB. Open surfaces only support surface tests. Static fit only. Read-only, use in model_recipe to commit.",
        json!({"scene":scene,
            "parts":{"type":"array","items":name,"minItems":1,"maxItems":16,"uniqueItems":true,
                "description":"Parts allowed to move independently, in search order. All other parts stay fixed."},
            "clearanceMm":{"type":"number","exclusiveMinimum":0,"maximum":1000,
                "description":"Required minimum gap from every other part, in mm."},
            "maxMoveMm":{"type":"number","exclusiveMinimum":0,"maximum":1000,
                "description":"Maximum translation of each selected part, in mm."}
        }), &["parts","clearanceMm","maxMoveMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"unit":"mm","name":"Meter","parts":[
            {"name":"Bezel","shape":{"type":"box","size":[80,40,4]}},
            {"name":"Visor","shape":{"type":"box","size":[74,4,25],"center":[0,18,14]}}
        ]},"parts":["Visor"],"clearanceMm":1,"maxMoveMm":2
    }]);
    d
}

fn packed(meshes: &[&Mesh]) -> Result<Vec<Mesh>> {
    let decoded = import::glb(&glb::packed(meshes)?)?.meshes;
    if !meshes
        .iter()
        .map(|m| &m.name)
        .eq(decoded.iter().map(|m| &m.name))
    {
        return Err("could not match all clearance parts after packing".into());
    }
    Ok(decoded)
}

fn seek(mut passes: impl FnMut(V, f64) -> Result<bool>, gap: f64, travel: f64) -> Result<V> {
    if passes([0.; 3], gap)? {
        return Ok([0.; 3]);
    }
    // Expand in shells so a closer passing sample on another axis wins.
    // A narrow feasible interval may fall between samples. Refine only
    // brackets with a known passing endpoint, never assume monotonicity.
    // Aim 2 microns beyond the minimum for regeneration, including
    // at exact sample boundaries. Still try the full travel at the
    // requested gap if there is no room for that reserve.
    let target = gap + 0.000_002;
    let stride = travel / 16.;
    for step in 1..=16 {
        let mut best = None;
        let mut distance = f64::INFINITY;
        for k in 0..3 {
            for sign in [1., -1.] {
                let at = |d: f64| {
                    let mut v = [0.; 3];
                    v[k] = sign * d;
                    v
                };
                let mut hi = stride * f64::from(step);
                if !passes(at(hi), target)? && (step != 16 || !passes(at(hi), gap)?) {
                    continue;
                }
                let mut lo = hi - stride;
                while hi - lo > 0.000_001 {
                    let mid = (lo + hi) / 2.;
                    if passes(at(mid), target)? {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                if hi < distance {
                    distance = hi;
                    best = Some(at(hi));
                }
            }
        }
        if let Some(offset) = best {
            return Ok(offset);
        }
    }
    Err("no sampled pose satisfies clearance within maxMoveMm".into())
}

fn search(
    mut native: Pose<'_>,
    mut packed: Pose<'_>,
    edit: &mut Edit<'_>,
    gap: f64,
    travel: f64,
    budget: &mut Budget,
) -> Result<Vec<V>> {
    let mut moves = vec![];
    for &i in &edit.selected {
        let part = &mut edit.scene.parts[i];
        let offset = seek(
            |offset, required| {
                native.place(i, offset, budget)?;
                if !native.clear(i, required, budget)? {
                    return Ok(false);
                }
                packed.place(i, offset, budget)?;
                packed.clear(i, required, budget)
            },
            gap,
            travel,
        )
        .map_err(|e| format!("part {:?}: {}", part.name, e.message))?;
        native.place(i, offset, budget)?;
        packed.place(i, offset, budget)?;
        if offset != [0.; 3] {
            translate(part, offset);
        }
        moves.push(offset);
    }
    Ok(moves)
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let gap = positive(arg(args, "clearanceMm")?)? / 1000.;
    let travel = positive(arg(args, "maxMoveMm")?)? / 1000.;
    if args.get("parts").is_none()
        || edit.selected.len() > 16
        || edit.meshes.len() < 2
        || !(0. < gap && gap <= 1. && 0. < travel && travel <= 1.)
    {
        return Err("expected 1..16 named parts, neighbours and distances up to 1000 mm".into());
    }
    if edit
        .meshes
        .iter()
        .map(|m| m.indices.len() / 3)
        .sum::<usize>()
        > 300_000
    {
        return Err("clearance fit supports up to 300000 triangles across the assembly".into());
    }
    let mut budget = Budget::new();
    let offsets = {
        let native = Model::new(&edit.meshes);
        let decoded = packed(&edit.meshes)?;
        let exported = Model::new(&decoded.iter().collect::<Vec<_>>());
        search(
            native.pose(),
            exported.pose(),
            &mut edit,
            gap,
            travel,
            &mut budget,
        )?
    };
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let native = Model::new(&meshes);
    let decoded = packed(&meshes)?;
    let exported = Model::new(&decoded.iter().collect::<Vec<_>>());
    let (a, b) = (native.pose(), exported.pose());
    let mut parts = vec![];
    for (&i, offset) in edit.selected.iter().zip(offsets) {
        let native = a.verify(i, gap, &mut budget)?;
        let packed = b.verify(i, gap, &mut budget)?;
        parts.push(
            json!({"part":meshes[i].name, "offsetMm":scale(offset,1000.),
            "native":native,"packed":packed}),
        );
    }
    let report = json!({"clearanceMm":args["clearanceMm"], "maxMoveMm":args["maxMoveMm"],
        "parts":parts, "surfaceOnly":{"native":native.open(),"packed":exported.open()}});
    Ok((
        json!({"scene":scene,"bakedParts":[],"clearance":report}),
        checked,
    ))
}
