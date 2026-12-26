//! Fit two external gears to fixed circular pins without moving either axis.
mod check;
mod layout;
pub(super) mod rocker;

use super::{arg, candidate, optional, valid_name, Edit, Part, Result, Session};
use crate::operations::tool;
use layout::Pair;
use serde_json::{json, Value};

pub(super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let teeth = json!({"type":"integer","minimum":18,"maximum":64});
    let mut d = tool("scene_fit_gears",
        "Fit a meshing pair of editable 20 degree involute spur gears to fixed parallel pins. Infer module, bore, phase and axial position. Return sampled native and Packed clearances and a coupled motion plan for review-motion. No session change or load simulation.",
        json!({"scene":scene,
          "parts":{"type":"array","items":name,"uniqueItems":true,"minItems":2,"maxItems":2,
            "description":"Driver and driven pins, in order. Each must be a solid circle profile extrusion."},
          "names":{"type":"array","items":name,"uniqueItems":true,"minItems":2,"maxItems":2,
            "description":"Output gear names in driver, driven order, distinct from the pins."},
          "driverTeeth":teeth,"drivenTeeth":teeth,
          "faceWidthMm":{"type":"number","exclusiveMinimum":0,
            "description":"Shared gear thickness centred in the axial overlap of both pins."},
          "boreClearanceMm":{"type":"number","minimum":0.01,"maximum":5,
            "description":"Minimum radial pin gap at rest, with up to 0.05 mm extra."},
          "backlashMm":{"type":"number","minimum":0.05,"maximum":2,
            "description":"Total circular backlash at pitch, at most half the module. Check at least a quarter of this as surface gap at 17 paired poses over one tooth."},
          "replace":{"type":"boolean","default":false,
            "description":"Replace both existing named parts, keeping their finishes. Omit to require two new names."}}),
        &["parts","names","driverTeeth","drivenTeeth","faceWidthMm","boreClearanceMm","backlashMm"]);
    let pin = |name: &str, x: f64| {
        json!({"name":name,"shape":{"type":"profile_extrusion",
        "origin":[x,0,0],"distance":0.012,"tolerance":0.00001,"profile":{"type":"circle","radius":0.004}}})
    };
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Pull toy","parts":[pin("Input pin",0.),pin("Output pin",0.06)]},
        "parts":["Input pin","Output pin"],"names":["Driver","Follower"],
        "driverTeeth":20,"drivenTeeth":40,"faceWidthMm":6,"boreClearanceMm":0.2,"backlashMm":0.2
    }]);
    d
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let names: [String; 2] = arg(args, "names")?;
    let replace = optional(args, "replace", false)?;
    if args.get("parts").is_none() || edit.selected.len() != 2 {
        return Err("select two pins in driver, driven order".into());
    }
    let pins = [edit.selected[0], edit.selected[1]];
    let parts = &mut edit.scene.parts;
    if names[0] == names[1]
        || names
            .iter()
            .any(|n| !valid_name(n) || pins.iter().any(|&i| parts[i].name == *n))
    {
        return Err("use two distinct gear names different from the pins".into());
    }
    let pair = Pair::new(pins.map(|i| &parts[i]), args, "faceWidthMm")?;
    let mut wheels = [0; 2];
    for (i, name) in names.into_iter().enumerate() {
        let shape = pair.shape(i)?;
        wheels[i] = match (replace, parts.iter().position(|p| p.name == name)) {
            (true, Some(index)) => {
                parts[index].shape = shape;
                index
            }
            (false, None) => {
                parts.push(Part {
                    name,
                    shape,
                    color: Some(["#D88841", "#168B89"][i].into()),
                    material: None,
                });
                parts.len() - 1
            }
            (true, None) => return Err(format!("missing gear to replace {name:?}").into()),
            (false, Some(_)) => return Err(format!("part {name:?} already exists").into()),
        };
    }
    let (scene, checked) = candidate(edit.scene)?;
    let meshes = checked.meshes();
    let gears = check::measure(&pair, wheels.map(|i| meshes[i]), pins.map(|i| meshes[i]))?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"gears":gears}),
        checked,
    ))
}
