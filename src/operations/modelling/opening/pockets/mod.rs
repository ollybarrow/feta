//! Recess one panel for the actual placements of several fixed inserts.
mod check;
use super::{
    super::{mesh, optional, Bounds},
    arg, candidate, index, normal, plate, project, tool, Edit, Result, Session,
};
use crate::model::Pocket;
use serde_json::{json, Value};

pub(in super::super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_fit_pockets",
        "Cut blind pockets in one profile extrusion or thin box for 1-8 named inserts. Each insert overlaps one panel face and stops inside. Infer face, footprint and depth. Preserve enclosed through holes. Check side clearance and floor contact on native and Packed geometry. Returns a scene with a baked panel mesh. Keep the original and replay the recipe to edit.",
        json!({"scene": scene, "parts":{"type":"array","items":name,"minItems":1,"maxItems":1},
        "fromParts":{"type":"array","items":name,"uniqueItems":true,"minItems":1,"maxItems":8,
            "description":"Fixed inserts in their final positions. Disjoint projected outlines, up to 1024 triangles each."},
        "clearanceMm":{"type":"number","minimum":0.01,"maximum":10,
            "description":"Minimum lateral gap around each whole projected mesh, in mm."},
        "minFloorMm":{"type":"number","exclusiveMinimum":0,"default":0.1,
            "description":"Minimum remaining panel thickness under each seat, excluding existing through holes."}}),
        &["parts","fromParts","clearanceMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Instrument","parts":[
          {"name":"Cover","shape":{"type":"box","size":[0.08,0.04,0.006]}},
          {"name":"Badge","shape":{"type":"box","center":[0,0,0.002],"size":[0.03,0.012,0.002]}}
        ]},"parts":["Cover"],"fromParts":["Badge"],"clearanceMm":0.25,"minFloorMm":3
    }]);
    d
}

// Use the same f32 extrema as the manufactured mesh. No inference from a
// distant reference, a wholly buried part, or an insert spanning both faces.
fn seat(panel: Bounds, insert: Bounds, k: usize, minimum: f64) -> Result<(bool, f64)> {
    let (lo, hi) = (panel.low[k], panel.high[k]);
    let (a, b) = (insert.low[k], insert.high[k]);
    let (high, floor, thickness) = if lo < a && a < hi && hi <= b {
        (true, a, a - lo)
    } else if a <= lo && lo < b && b < hi {
        (false, b, hi - b)
    } else {
        return Err("insert must overlap exactly one panel face and stop inside".into());
    };
    if thickness * 1000. < minimum {
        return Err(format!("remaining floor {} mm below minFloorMm", thickness * 1000.).into());
    }
    Ok((high, floor))
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if edit.selected.len() != 1 || args.get("parts").is_none() {
        return Err("select one target panel".into());
    }
    let target = edit.selected[0];
    let names: Vec<&str> = arg(args, "fromParts")?;
    let mm: f64 = arg(args, "clearanceMm")?;
    let minimum: f64 = optional(args, "minFloorMm", 0.1)?;
    if !(1..=8).contains(&names.len()) || !(0.01..=10.).contains(&mm) || minimum <= 0. {
        return Err("expected 1-8 inserts, clearanceMm 0.01-10 and positive minFloorMm".into());
    }
    let mut sources = Vec::new();
    for name in names {
        let i = index(&edit.scene, name)?;
        if i == target || sources.contains(&i) {
            return Err("inserts must be distinct from each other and the panel".into());
        }
        sources.push(i);
    }
    let panel = &mut edit.scene.parts[target];
    let k = normal(&panel.shape)?;
    let spec = plate(&mut panel.shape, k)?;
    let axes = spec.plane.axes();
    let bounds = edit.bounds[target];
    let mut cuts = Vec::new();
    for &i in &sources {
        let (high, floor) = seat(bounds, edit.bounds[i], k, minimum)?;
        let ring = project::outline(edit.meshes[i], axes, mm / 1000.)?;
        cuts.push(Pocket {
            ring,
            floor,
            end: high == (spec.distance > 0.),
        });
    }
    let (raw, samples) = spec.pocketed(&mut cuts)?;
    let start = if spec.distance > 0. {
        bounds.low[k]
    } else {
        bounds.high[k]
    };
    let end = if spec.distance > 0. {
        bounds.high[k]
    } else {
        bounds.low[k]
    };
    panel.shape = mesh::indexed(&raw);
    panel
        .material
        .get_or_insert_with(Default::default)
        .keep_positions = true;
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let panel = meshes[target];
    let mut inserts = vec![panel];
    inserts.extend(sources.iter().map(|&i| meshes[i]));
    let reports = check::measure(&inserts, &cuts, samples, axes, [start, end], mm)?;
    Ok((
        json!({"scene":scene,"bakedParts":[panel.name],"pockets":reports}),
        checked,
    ))
}
