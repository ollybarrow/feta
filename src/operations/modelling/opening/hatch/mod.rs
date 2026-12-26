//! Infer a shared panel cut, mating lid, stock hardware and straight service stroke.
mod design;
mod schema;
mod sweep;

use super::{
    super::{fasteners, Bounds, V},
    arg, index, name, normal, plate, Edit, Point, Result, Session,
};
use crate::{glb, inspect::import, model::Mesh};
use design::Design;
pub(in super::super) use schema::descriptor;
use serde_json::{json, Value};
use std::collections::HashSet;

const HEAD_MM: f64 = 3.;

fn motion(d: &Design, panel: &str, cover: &str, moving: &[&str], bolts: &[&str]) -> Value {
    let mut lid = vec![format!("part:{cover}")];
    lid.extend(bolts.iter().map(|n| format!("part:{n}")));
    let module: Vec<_> = moving.iter().map(|n| format!("part:{n}")).collect();
    json!({"name":"Remove cover and service module","duration":3,"fps":12,
        "joints":[
            {"id":"open","kind":"slider","axis":d.axis,"parts":lid,
             "ease":"smooth","keys":[[0,0],[1.4,d.withdrawal],[3,d.withdrawal]]},
            {"id":"extract","kind":"slider","axis":d.axis,"parts":module,
             "ease":"smooth","keys":[[0,0],[1.6,0],[3,d.lift]]}
        ],"checks":[{"kind":"clearance","a":module,"b":[format!("part:{panel}")],
              "min":d.gap,"probe":d.gap+0.0001}]})
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if args.get("parts").is_none() || edit.selected.len() != 1 {
        return Err("select a single access panel".into());
    }
    let target = edit.selected[0];
    let cover = name(args, "cover")?;
    if cover.len() > 119 || edit.scene.parts.iter().any(|p| p.name == cover) {
        return Err("choose a new cover name up to 119 bytes".into());
    }
    let names: Vec<&str> = arg(args, "fromParts")?;
    if !(1..=16).contains(&names.len()) {
        return Err("choose 1 to 16 service parts".into());
    }
    let mut seen = HashSet::from([target]);
    for n in &names {
        if !seen.insert(index(&edit.scene, n)?) {
            return Err("service parts must be distinct and exclude the panel".into());
        }
    }
    seen.remove(&target);
    let group = Bounds::of(
        seen.into_iter()
            .flat_map(|i| [edit.bounds[i].low, edit.bounds[i].high]),
    );
    let panel = edit.scene.parts[target].name.clone();
    let shape = &mut edit.scene.parts[target].shape;
    let k = normal(shape)?;
    let spec = plate(shape, k)?;
    let rear_start = spec.holes.len() + 1;
    let (mut design, lid) = design::cut(spec, group, cover, args)?;
    let plates = [edit.scene.parts.len(), target];
    edit.scene.parts.push(lid);

    let hardware = json!({"prefix":cover,"diameterMm":3,"headDiameterMm":5.5,"headHeightMm":HEAD_MM,
        "nutAcrossFlatsMm":5.5,"nutHeightMm":2.4,"stockLengthsMm":args["stockLengthsMm"],
        "minClearanceMm":0.15,"minProtrusionMm":1});
    let (mut reply, checked) = fasteners::install(edit.scene, plates, &hardware, rear_start)?;
    let fasteners = reply["fasteners"].take();
    // Long stock can reach deeper than the electronics. Clear the tips
    // as well as the lid before the module starts moving.
    let length = fasteners["lengthMm"]
        .as_f64()
        .ok_or("missing bolt length")?;
    design.withdrawal = design.withdrawal.max(length / 1000. + 0.01);
    let bolts: Vec<_> = fasteners["joints"]
        .as_array()
        .ok_or("missing hatch joints")?
        .iter()
        .map(|j| j["bolt"].as_str().ok_or("missing bolt name"))
        .collect::<std::result::Result<_, _>>()?;
    let meshes = checked.meshes();
    let packed = import::glb(&glb::packed(&meshes)?)?;
    let measure = |m: &[&Mesh]| sweep::measure(m, &design, &panel, cover, &names, &bolts);
    let native = measure(&meshes)?;
    let delivered = measure(&packed.meshes.iter().collect::<Vec<_>>())?;
    let plan = motion(&design, &panel, cover, &names, &bolts);
    let mm = |pair: Point| pair.map(|x| x * 1000.);
    let report = json!({"panel":panel,"cover":cover,"fromParts":names,
        "openingSizeMm":mm(design.opening),"coverSizeMm":mm(design.cover),
        "nativeGapMm":native,"packedGapMm":delivered,"fasteners":fasteners,"motion":plan});
    Ok((
        json!({"scene":reply["scene"].take(),"bakedParts":[],"hatch":report}),
        checked,
    ))
}
