//! Cut full-length shelf housings without baking or moving the shelf stock.
mod check;
pub(in super::super) mod cross;
mod profile;

use super::{
    super::{optional, Bounds},
    arg, candidate, index, normal, tool, Edit, Result, Session,
};
use crate::model::Shape;
use serde_json::{json, Value};

pub(in super::super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let mut d = tool("scene_fit_dados",
        "Cut edge-to-edge dado joints for fixed shelves or dividers in one or two parallel box panels. Infer thickness from each box's unique shortest dimension. Return editable profile extrusions and a cut list with native and Packed gap checks. Replay on uncut stock after a shelf moves. Does not change the session.",
        json!({"scene":scene,
          "parts":{"type":"array","items":name,"uniqueItems":true,"minItems":1,"maxItems":2,
            "description":"Panel boxes to cut."},
          "fromParts":{"type":"array","items":name,"uniqueItems":true,"minItems":1,"maxItems":12,
            "description":"Parallel box shelves perpendicular to the panels. Each shelf must enter exactly one broad face of each panel and stop inside. Separate the groove intervals even on opposite faces."},
          "clearanceMm":{"type":"number","minimum":0.01,"maximum":10,
            "description":"Minimum gap at each cheek and the floor, in mm."},
          "minWebMm":{"type":"number","exclusiveMinimum":0,"default":0.1,
            "description":"Minimum stock behind, between and to either side of grooves, in mm."}}),
        &["parts","fromParts","clearanceMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Cabinet","parts":[
          {"name":"Side","shape":{"type":"box","center":[-0.06,0,0],"size":[0.018,0.24,0.1]}},
          {"name":"Shelf","shape":{"type":"box","size":[0.114,0.014,0.1]}}
        ]},"parts":["Side"],"fromParts":["Shelf"],"clearanceMm":0.2,"minWebMm":4
    }]);
    d
}

struct Cut {
    source: usize,
    high: bool,
    face: f64,
    floor: f64,
    start: f64,
    end: f64,
    remaining: f64,
}

struct Layout {
    target: usize,
    stock: Bounds,
    thickness: usize,
    width: usize,
    run: usize,
    cuts: Vec<Cut>,
}

fn direction(edit: &Edit, indices: &[usize]) -> Result<usize> {
    let axis = normal(&edit.scene.parts[indices[0]].shape)?;
    for &i in indices {
        let part = &edit.scene.parts[i];
        if !matches!(part.shape, Shape::Box { .. }) || normal(&part.shape)? != axis {
            return Err(format!("expected parallel boxes, check {:?}", part.name).into());
        }
    }
    Ok(axis)
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let names: Vec<&str> = arg(args, "fromParts")?;
    let mm: f64 = arg(args, "clearanceMm")?;
    let minimum: f64 = optional(args, "minWebMm", 0.1)?;
    if args.get("parts").is_none() || !(1..=2).contains(&edit.selected.len()) {
        return Err("select one or two panels".into());
    }
    if !(1..=12).contains(&names.len()) || !(0.01..=10.).contains(&mm) || minimum <= 0. {
        return Err("expected 1-12 shelves, clearanceMm 0.01-10 and positive minWebMm".into());
    }
    let mut sources = Vec::new();
    for name in names {
        let i = index(&edit.scene, name)?;
        if edit.selected.contains(&i) || sources.contains(&i) {
            return Err("use distinct shelf and panel names".into());
        }
        sources.push(i);
    }
    let thickness = direction(&edit, &edit.selected)?;
    let width = direction(&edit, &sources)?;
    if thickness == width {
        return Err("shelves must be perpendicular to the panels".into());
    }
    let packed = check::delivered(&edit.meshes, &sources)?;
    let mut layouts = Vec::new();
    for &target in &edit.selected {
        let mut layout = Layout {
            target,
            stock: edit.bounds[target],
            thickness,
            width,
            run: 3 - thickness - width,
            cuts: Vec::new(),
        };
        for (&i, &bounds) in sources.iter().zip(&packed) {
            let cut = layout.fit(i, edit.bounds[i], bounds, mm).map_err(|e| {
                format!(
                    "{:?} into {:?}: {e}",
                    edit.scene.parts[i].name, edit.scene.parts[target].name
                )
            })?;
            layout.cuts.push(cut);
        }
        edit.scene.parts[target].shape = layout.profile(minimum)?;
        layouts.push(layout);
    }
    let (scene, checked) = candidate(edit.scene)?;
    let reports = check::measure(&checked.meshes(), &layouts, &sources, mm)?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"dados":reports}),
        checked,
    ))
}
