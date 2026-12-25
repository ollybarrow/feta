//! Geometry-only FDM plate sets. Never slice, scale, repair or mutate the assembly.
use super::{count, number, package::Bundle, tool, Fault, Session};
use crate::{exchange, manufacture, model::Mesh, operations::delivery, printing};
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) fn descriptor() -> Value {
    let mut d = tool("print_plates",
        "Pack named solids at full scale across multiple print beds. Auto-orient each before nesting. Return a ZIP with one verified 3MF per plate and a placement manifest. Review wall and overhang findings before slicing. Up to 128 parts and 150000 triangles.",
        json!({
            "scene":{"type":"object","description":"Optional separate design. Omit for the loaded revision."},
            "parts":{"type":"array","minItems":1,"maxItems":128,"uniqueItems":true,
                "items":{"type":"string","minLength":1,"maxLength":128},
                "description":"Exact names to print once each. Omit electronics, fixings and other purchased parts from this list."},
            "bedMm":{"type":"array","minItems":3,"maxItems":3,"items":number(1.,5000.),
                "description":"Usable width, depth and build height in mm."},
            "marginMm":{"type":"number","minimum":0,"maximum":1000,"default":5},
            "gapMm":{"type":"number","minimum":0,"maximum":1000,"default":5},
            "maxPlates":count(64)
        }), &["parts","bedMm"]);
    d["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Housing","unit":"mm","parts":[
            {"name":"Base","shape":{"type":"box","size":[160,82,3]}},
            {"name":"Lid","shape":{"type":"box","center":[0,0,20],"size":[160,82,2]}}]},
        "parts":["Base","Lid"],"bedMm":[200,160,55],"maxPlates":2
    }]);
    d
}

// 3MF welds seams and reorders shells. Compare oriented triangles by their
// exact float32 positions, allowing cyclic permutations and signed zero.
fn faces(mesh: &Mesh) -> Vec<[[u32; 3]; 3]> {
    let mut faces = Vec::with_capacity(mesh.indices.len() / 3);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] =
            tri.map(|i| mesh.positions[i as usize].map(|x| if x == 0. { 0 } else { x.to_bits() }));
        faces.push([a, b, c].min([b, c, a]).min([c, a, b]));
    }
    faces.sort_unstable();
    faces
}

fn verify(placed: &[Mesh], bytes: &[u8]) -> Result<Value, Fault> {
    let actual = printing::three_mf::read(bytes)?;
    if actual.len() != placed.len() {
        return Err("3MF build item count changed".into());
    }
    for (a, b) in placed.iter().zip(&actual) {
        if a.name != b.name || faces(a) != faces(b) {
            return Err(format!("3MF changed name, geometry or winding for {:?}", a.name).into());
        }
    }
    let checks = manufacture::inspect_meshes(&actual.iter().collect::<Vec<_>>(), 0.8, 45.)?;
    for part in checks["parts"].as_array().unwrap() {
        if part["watertight"] != true
            || part["orientation_ok"] != true
            || part["zero_volume_shells"] != 0
            || part["components"] != 1
        {
            return Err(format!(
                "{} must be one closed, consistently oriented solid",
                part["name"]
            )
            .into());
        }
    }
    Ok(checks)
}

pub(super) fn build(input: &Session, args: &Value) -> Result<Value, Fault> {
    let names: Vec<String> = serde_json::from_value(args["parts"].clone())?;
    let mut missing = HashSet::new();
    for name in names {
        if !missing.insert(name) {
            return Err("select each part just once".into());
        }
    }
    let source: Vec<_> = input
        .meshes()
        .into_iter()
        .filter(|m| missing.remove(m.name.as_str()))
        .collect();
    if let Some(name) = missing.iter().min() {
        return Err(format!("unknown print part {name:?}").into());
    }
    if source.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 150_000 {
        return Err("plate set exceeds 150000 triangles, split the selection".into());
    }
    let bed = serde_json::from_value(args["bedMm"].clone())?;
    let gap = args["gapMm"].as_f64().unwrap_or(5.);
    let margin = args["marginMm"].as_f64().unwrap_or(5.);
    let max = args["maxPlates"].as_u64().unwrap_or(64) as usize;
    let trays = printing::arrange_set(&source, bed, margin, gap, max)?;
    let mut plates = vec![];
    let mut archive = Bundle::new();
    let mut seen = HashSet::new();
    for (index, (placed, mut layout)) in trays.into_iter().enumerate() {
        let file = format!("plate-{:02}.3mf", index + 1);
        let bytes = exchange::plate_3mf(&placed.iter().collect::<Vec<_>>(), 1)?;
        let checks = verify(&placed, &bytes)?;
        for m in &placed {
            if !seen.insert(m.name.clone()) {
                return Err("duplicate part on print plates".into());
            }
        }
        archive.add(&file, &bytes)?;
        plates.push(json!({"file":file,"bytes":bytes.len(),"checks":checks,
            "placements":layout["placements"].take()}));
    }
    if source.iter().any(|m| !seen.contains(&m.name)) {
        return Err("incomplete plate set".into());
    }
    let manifest = json!({"revision":args.get("scene").is_none().then_some(input.revision),
        "bedMm":bed,"gapMm":gap,"marginMm":margin,"plateCount":plates.len(),"partCount":source.len(),
        "scale":1,"plates":plates,"review":"Check supports, adhesion, thin walls and final placement in your slicer. No machine instructions included."});
    archive.add("manifest.json", &serde_json::to_vec_pretty(&manifest)?)?;
    let bytes = archive.finish()?;
    if bytes.len() > 6 << 20 {
        return Err("plate ZIP exceeds 6 MiB, split the selection".into());
    }
    let mut result = delivery::resource("plate-set.zip", "application/zip", &bytes);
    result["manifest"] = manifest;
    Ok(result)
}
