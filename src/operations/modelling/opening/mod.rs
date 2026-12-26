//! Fit a through opening for a complete part translated along the panel normal.
pub(super) mod dados;
pub(super) mod hatch;
pub(super) mod keyholes;
pub(super) mod pockets;
mod project;
pub(super) mod shelf;
pub(super) mod split;
pub(super) mod template;
pub(super) mod vents;
mod verify;

use super::{arg, candidate, index, name, parts::plate, Edit, Result, Session};
use crate::{
    model::{Contour, Shape},
    operations::tool,
};
use serde_json::{json, Value};

type Point = [f64; 2];

pub(super) fn descriptors(name: &Value, scene: &Value) -> [Value; 10] {
    [
        descriptor(name, scene),
        dados::descriptor(name, scene),
        dados::cross::descriptor(name, scene),
        pockets::descriptor(name, scene),
        shelf::descriptor(name, scene),
        keyholes::descriptor(name, scene),
        vents::descriptor(name, scene),
        hatch::descriptor(name, scene),
        split::descriptor(name, scene),
        template::descriptor(name, scene),
    ]
}

fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_fit_opening",
        "Cut an editable through opening around one named part's entire projected mesh (up to 1024 triangles), including concave outlines. Select one profile extrusion or thin box. The part must span the panel thickness. Check clearance on native and Packed surfaces. Returns a scene without changing the session.",
        json!({"scene":scene,"parts":{"type":"array","items":name,"minItems":1,"maxItems":1},
           "fromPart":{"type":"string","minLength":1,"maxLength":128,
             "description":"Exact name of the component that must pass straight through the panel, including any flanges."},
           "clearanceMm":{"type":"number","minimum":0.01,"maximum":10,
             "description":"Required minimum side clearance in mm. Allows up to 0.05 mm extra at the closest point."}}),
        &["parts","fromPart","clearanceMm"]);
    d["inputSchema"]["examples"] = json!([{
      "scene":{"version":1,"name":"Console","parts":[
        {"name":"Panel","shape":{"type":"box","size":[0.08,0.04,0.003]}},
        {"name":"Switch","shape":{"type":"box","center":[-0.02,0.,0.],"size":[0.018,0.012,0.015]}}
      ]},"parts":["Panel"],"fromPart":"Switch","clearanceMm":0.25
    }]);
    d
}

fn normal(shape: &Shape) -> Result<usize> {
    match shape {
        Shape::ProfileExtrusion(s) => Ok(s.plane.axes()[2]),
        Shape::Box { size, .. } => {
            let mut axes = [0, 1, 2];
            axes.sort_by(|&a, &b| size[a].total_cmp(&size[b]));
            if size[axes[0]] == size[axes[1]] {
                return Err("target box needs a unique thinnest dimension".into());
            }
            Ok(axes[0])
        }
        _ => Err("expected a box or profile extrusion for the panel".into()),
    }
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if edit.selected.len() != 1 || args.get("parts").is_none() {
        return Err("select one target panel".into());
    }
    let target = edit.selected[0];
    let source = index(&edit.scene, name(args, "fromPart")?)?;
    if target == source {
        return Err("the component must be distinct from the panel".into());
    }
    let mm: f64 = arg(args, "clearanceMm")?;
    if !(0.01..=10.).contains(&mm) {
        return Err("clearanceMm must be between 0.01 and 10 mm".into());
    }
    let shape = &mut edit.scene.parts[target].shape;
    let k = normal(shape)?;
    let panel = edit.bounds[target];
    let component = edit.bounds[source];
    if component.low[k] > panel.low[k] || component.high[k] < panel.high[k] {
        return Err("component must reach both faces of the panel".into());
    }

    let spec = plate(shape, k)?;
    let axes = spec.plane.axes();
    let [u, v, _] = axes;
    let mid = spec.origin[k] + 0.5 * spec.distance;
    let mut ring = project::outline(edit.meshes[source], axes, mm / 1000.)?;
    let mut points = Vec::with_capacity(ring.len());
    // Check the actual f32 boundary used for tessellation, including the
    // sketch-origin round trip. Keep the saved contour in local coordinates.
    for p in &mut ring {
        let local = [p[0] - spec.origin[u], p[1] - spec.origin[v]];
        points.push(local);
        *p = [
            f64::from((local[0] + spec.origin[u]) as f32),
            f64::from((local[1] + spec.origin[v]) as f32),
        ];
    }
    spec.holes.push(Contour::Polygon { points });
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let report = verify::measure(meshes[target], meshes[source], axes, &ring, mid, mm)?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"opening":report}),
        checked,
    ))
}
