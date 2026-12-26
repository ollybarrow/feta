//! Fit stock through bolts and hex nuts to a pair of approved panels.
mod check;
mod layout;
mod recess;
mod stock;

use super::{arg, candidate, name, optional, positive, projection, Edit, Part, Result, Session, V};
use crate::{model::Shape, operations::tool};
use layout::Pattern;
use serde_json::{json, Value};

pub(super) fn descriptor(name: &Value, scene: &Value) -> Value {
    let length = json!({"type":"number","exclusiveMinimum":0});
    let mut d = tool("scene_fit_fasteners",
        "Fit editable smooth bolts and hex nuts to all matching circular bores of two parallel profile extrusions. Pick the shortest feasible stock length. Optional recess cuts both panels for flush heads and nut traps. Check native and Packed radial clearance through the stack. No threads, torque or strength simulation. Returns an editable scene without changing the session.",
        json!({"scene":scene,
            "parts":{"type":"array","items":name,"minItems":2,"maxItems":2,"uniqueItems":true,
                "description":"Head side then nut side. Require 1 to 16 coaxial pairs. The outer faces set the grip, including any space between plates."},
            "prefix":{"type":"string","minLength":1,"maxLength":119,
                "description":"Names are '<prefix> 1 Bolt', '<prefix> 1 Nut', etc. in first panel bore order."},
            "diameterMm":length,"headDiameterMm":length,"headHeightMm":length,
            "nutAcrossFlatsMm":length,"nutHeightMm":length,
            "stockLengthsMm":{"type":"array","items":length,"minItems":1,"maxItems":64,
                "description":"Available bolt lengths from under the head to the tip, in millimetres."},
            "minProtrusionMm":{"type":"number","minimum":0,
                "description":"Minimum nominal length beyond the nut, in millimetres."},
            "minClearanceMm":{"type":"number","minimum":0,
                "description":"Required radial shank clearance in the assembly, in mm. The mating nut has a separate 0.05 mm nominal radial allowance."},
            "recess":stock::schema(),
            "replace":{"type":"boolean","default":false,
                "description":"Replace the complete named hardware set and retain its finishes. Omit to require new names."}}),
        &["parts","prefix","diameterMm","headDiameterMm","headHeightMm","nutAcrossFlatsMm","nutHeightMm","stockLengthsMm","minProtrusionMm","minClearanceMm"]);
    let panel = |name: &str, z: f64| {
        json!({"name":name,"shape":{"type":"profile_extrusion",
        "origin":[0,0,z],"distance":3,"tolerance":0.01,"profile":{"type":"rectangle","size":[40,20]},
        "holes":[{"type":"circle","radius":2.25}]}})
    };
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Mount","unit":"mm","parts":[panel("Top",3.),panel("Base",0.)]},
        "parts":["Top","Base"],"prefix":"M4","diameterMm":4,"headDiameterMm":7,"headHeightMm":4,
        "nutAcrossFlatsMm":7,"nutHeightMm":3.2,"stockLengthsMm":[10,12,16],
        "minProtrusionMm":2,"minClearanceMm":0.15
    }]);
    d
}

fn insert(
    parts: &mut Vec<Part>,
    name: String,
    shape: Shape,
    replace: bool,
    color: &str,
) -> Result<usize> {
    let turned = matches!(shape, Shape::Lathe(_));
    let index = match (replace, parts.iter().position(|p| p.name == name)) {
        (true, Some(i)) => {
            if !matches!(
                (&parts[i].shape, &shape),
                (Shape::Lathe(_), Shape::Lathe(_))
                    | (Shape::ProfileExtrusion(_), Shape::ProfileExtrusion(_))
            ) {
                return Err(format!("incompatible part to replace {name:?}").into());
            }
            parts[i].shape = shape;
            i
        }
        (false, None) => {
            parts.push(Part {
                name,
                shape,
                color: Some(color.into()),
                material: None,
            });
            parts.len() - 1
        }
        (true, None) => return Err(format!("missing fastener to replace {name:?}").into()),
        (false, Some(_)) => return Err(format!("part {name:?} already exists").into()),
    };
    // A long shaft can lose more than the seating tolerance to position
    // quantization. Profile extrusions already protect their coordinates.
    if turned {
        parts[index]
            .material
            .get_or_insert_with(Default::default)
            .keep_positions = true;
    }
    Ok(index)
}

pub(super) fn solve(edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    let prefix = name(args, "prefix")?;
    if args.get("parts").is_none() || edit.selected.len() != 2 || prefix.len() > 119 {
        return Err("provide a short prefix and select two plates in head, nut order".into());
    }
    let plates = [edit.selected[0], edit.selected[1]];
    install(edit.scene, plates, args, 0)
}

// A hatch adds its own matched bores after the original panel cuts.
// Keep all cuts in the bearing-area and stack clearance checks.
pub(super) fn install(
    mut scene: super::Scene,
    plates: [usize; 2],
    args: &Value,
    rear_start: usize,
) -> Result<(Value, Session)> {
    let prefix = name(args, "prefix")?;
    let replace = optional(args, "replace", false)?;
    let parts = &mut scene.parts;
    let pattern = Pattern::new(plates.map(|i| &parts[i]), args, rear_start)?;
    // A smaller replacement pattern must not strand hardware from a
    // previous revision. Require a fresh prefix or a clean seed instead.
    for id in pattern.seats.len() + 1..=16 {
        for kind in ["Bolt", "Nut"] {
            let reserved = format!("{prefix} {id} {kind}");
            if parts.iter().any(|p| p.name == reserved) {
                return Err(
                    format!("unexpected hardware name {reserved:?} outside this pattern").into(),
                );
            }
        }
    }
    let mut pairs = Vec::new();
    for (i, &seat) in pattern.seats.iter().enumerate() {
        let id = format!("{prefix} {}", i + 1);
        let bolt = format!("{id} Bolt");
        let nut = format!("{id} Nut");
        if plates
            .iter()
            .any(|&i| parts[i].name == bolt || parts[i].name == nut)
        {
            return Err("fastener names cannot replace a selected plate".into());
        }
        pairs.push([
            insert(parts, bolt, pattern.bolt(seat), replace, "#E59F52")?,
            insert(parts, nut, pattern.nut(seat), replace, "#7D909F")?,
        ]);
    }
    let mut baked = Vec::new();
    if let Some(fit) = &pattern.recess {
        for (side, index) in plates.into_iter().enumerate() {
            fit.cut(&pattern, &mut parts[index], side)?;
            baked.push(parts[index].name.clone());
        }
    }
    let (scene, checked) = candidate(scene)?;
    let report = check::measure(&pattern, plates, &pairs, &checked.meshes())?;
    Ok((
        json!({"scene":scene,"bakedParts":baked,"fasteners":report}),
        checked,
    ))
}
