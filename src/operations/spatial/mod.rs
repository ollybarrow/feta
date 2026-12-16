//! Read-only measurements on the session's generated, world-space triangles.
//! Feature identifiers are deterministic within a part and geometry revision.
mod features;
mod space;
mod views;

use super::{tool, Fault};
use crate::{
    collision::bvh::Bounds,
    manufacture::topology::Geometry,
    model::{
        math::{add, cross, dot, scale, sub, V},
        Mesh,
    },
    session::Session,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) use space::interference;

pub(super) fn descriptors() -> Vec<Value> {
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let parts = json!({"type":"array","items":name,"minItems":1,"uniqueItems":true,
        "description":"Exact part names. Omit to use the whole scene."});
    let vector = json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3});
    let limit = json!({"type":"integer","minimum":1,"maximum":128,"default":32});
    let clearance = json!({"type":"number","minimum":0,"maximum":1e9,"default":0});
    vec![
        tool("inspect_geometry", "Measure part bounds, area, enclosed volume, volume centroid and welded mesh topology in metres.",
            json!({"parts":parts}), &[]),
        tool("query_faces", "List planar mesh faces and boundary edge IDs on a part. Filter faces by normal or area. Use kind=edges to inspect the edges. IDs are scoped to part and revision.",
            json!({"part":name,"kind":{"type":"string","enum":["faces","edges"]},
                "normal":vector,"maxAngleDeg":{"type":"number","minimum":0,"maximum":180,"description":"Cone half-angle around normal, default 1 degree."},
                "minAreaM2":{"type":"number","minimum":0},"offset":{"type":"integer","minimum":0},"limit":limit}), &["part"]),
        tool("measure_between", "Measure the shortest surface gap in metres with witness points on parts a and b. Optionally supply featureA or featureB from query_faces to select a face or edge.",
            json!({"a":name,"b":name,"featureA":name,"featureB":name}), &["a","b"]),
        tool("detect_interference", "Find touching or crossing surfaces, solid containment and gaps at or below clearance in metres. Open or inconsistent surfaces only support surface tests.",
            json!({"parts":parts,"clearance":clearance,"limit":limit}), &[]),
        tool("find_free_space", "Find a placement for an axis-aligned box inside min..max in metres. Avoid selected parts' bounding boxes with clearance on all axes. Conservative for curved or hollow geometry.",
            json!({"min":vector,"max":vector,"size":vector,"parts":parts,"clearance":clearance}), &["min","max","size"]),
        tool("section_view", "Slice part geometry into an SVG, PDF or DXF drawing. sectionMm is a signed world coordinate in mm along Z for front, X for side or Y for top.",
            json!({"view":{"type":"string","enum":["front","side","top"]},"sectionMm":{"type":"number"},
                "format":{"type":"string","enum":["svg","pdf","dxf"]},"parts":parts}), &["view","sectionMm"]),
        tool("visual_compare", "Compare a centre-cropped PNG reference with a fresh orthographic preview of the scene. Reports pixel errors and differing bounds. Matches preview settings at 64–768 px.",
            json!({"referenceBase64":{"type":"string","minLength":1},
                "view":{"type":"string","enum":["iso","front","side","top"]},
                "background":{"type":"string"},"threshold":{"type":"integer","minimum":0,"maximum":255,"default":0}}), &["referenceBase64"]),
        tool("explain_model", "Summarise the assembly, identify likely moving parts and inferred joints, and distinguish geometric evidence from assumptions.",
            json!({"parts":parts}), &[]),
    ]
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, Fault> {
    let value = args
        .get(key)
        .ok_or_else(|| format!("missing argument {key:?}"))?;
    serde_json::from_value(value.clone()).map_err(|e| format!("invalid {key}: {e}").into())
}

fn optional<T: DeserializeOwned>(args: &Value, key: &str, default: T) -> Result<T, Fault> {
    if args.get(key).is_some() {
        arg(args, key)
    } else {
        Ok(default)
    }
}

fn page_limit(args: &Value) -> Result<usize, Fault> {
    let limit = optional(args, "limit", 32)?;
    if !(1..=128).contains(&limit) {
        return Err("limit must be 1..128".into());
    }
    Ok(limit)
}

fn part<'a>(meshes: &[&'a Mesh], name: &str) -> Result<&'a Mesh, Fault> {
    meshes
        .iter()
        .copied()
        .find(|m| m.name == name)
        .ok_or_else(|| format!("unknown part {name:?}").into())
}

fn bounds(m: &Mesh) -> Bounds {
    Bounds::of(
        m.indices
            .iter()
            .map(|&i| m.positions[i as usize].map(f64::from)),
    )
}

fn area_vector([a, b, c]: [V; 3]) -> V {
    scale(cross(sub(b, a), sub(c, a)), 0.5)
}

fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}

pub(super) fn inspect(m: &Mesh) -> Value {
    let g = Geometry::new(m);
    let stats = g.analyze().stats;
    let b = bounds(m);
    let mut area = 0.;
    let mut volume6 = 0.;
    let mut moment = [0.; 3];
    // Integrate tetrahedra relative to a nearby point to reduce cancellation.
    let origin = scale(add(b.low, b.high), 0.5);
    for &f in &g.faces {
        let p = g.vertices(f);
        area += length(area_vector(p));
        let [a, b, c] = p.map(|p| sub(p, origin));
        let v = dot(a, cross(b, c));
        volume6 += v;
        moment = add(moment, scale(add(add(a, b), c), v));
    }
    let solid =
        stats.watertight() && stats.oriented() && stats.zero_volume_shells == 0 && volume6 > 0.;
    json!({"part":m.name,"bounds":[b.low,b.high],"size":sub(b.high,b.low),
        "triangles":g.faces.len(),"weldedVertices":g.points.len(),"areaM2":area,
        "volumeM3":solid.then_some(volume6/6.),
        "volumeCentroid":solid.then(|| add(origin,scale(moment,0.25/volume6))),
        "watertight":stats.watertight(),"topology":stats})
}

fn explain(meshes: &[&Mesh]) -> Result<Value, Fault> {
    // Keep textures and other large attributes out of geometry inference.
    let geometry = meshes
        .iter()
        .map(|m| Mesh {
            name: m.name.clone(),
            positions: m.positions.clone(),
            indices: m.indices.clone(),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let (analysis, plan) = crate::mechanics::analyze(&geometry)?;
    let extent = Bounds::of(meshes.iter().flat_map(|m| {
        let b = bounds(m);
        [b.low, b.high]
    }));
    let joints = plan
        .map(|mut p| p["joints"].take())
        .unwrap_or_else(|| json!([]));
    let mut motion = if analysis["recognized"] == true {
        format!(
            "Geometry suggests {} joints affecting {} parts.",
            joints.as_array().map_or(0, Vec::len),
            analysis["movingParts"]
        )
    } else {
        "The geometry alone does not establish a supported moving mechanism.".to_owned()
    };
    // Describe the mechanical consequence of supported features.
    // Keep the complete list of proposals and confidence scores in analysis.
    if let Some(features) = analysis["features"].as_array() {
        if let Some(pair) = features
            .iter()
            .find(|f| f["ratio"].is_number() && f["animated"] == true)
        {
            let direction = if pair["ratio"].as_f64().unwrap_or_default() < 0. {
                "opposite"
            } else {
                "same"
            };
            motion.push_str(&format!(" The inferred {}-tooth driver turns the {}-tooth output in the {direction} direction.",pair["driver"]["teeth"],pair["driven"]["teeth"]));
        }
        if features.iter().any(|f| f["kind"] == "wheel") {
            motion.push_str(" The inferred wheels rotate around their measured axes.");
        }
        if features.iter().any(|f| f["kind"] == "fork") {
            motion.push_str(" The fork can slide along its axis.");
        }
        if features.iter().any(|f| f["kind"] == "swingarm") {
            motion.push_str(" The swingarm pivots around its mounting pin.");
        }
    }
    let noun = if meshes.len() == 1 { "part" } else { "parts" };
    Ok(
        json!({"summary":format!("{} {noun}. {motion}",meshes.len()),"units":"m",
        "bounds":[extent.low,extent.high],"size":sub(extent.high,extent.low),
        "inferredJoints":joints,"analysis":analysis}),
    )
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let mut meshes = s.meshes();
    if args.get("parts").is_some() {
        let names: Vec<String> = arg(&args, "parts")?;
        if names.is_empty()
            || names.len() > meshes.len()
            || names.iter().collect::<HashSet<_>>().len() != names.len()
        {
            return Err("parts must select one or more distinct scene parts".into());
        }
        meshes = names
            .iter()
            .map(|n| part(&meshes, n))
            .collect::<Result<_, _>>()?;
    }
    if meshes.is_empty() && op != "find_free_space" {
        return Err("load or put a part before spatial inspection".into());
    }
    let clearance = optional(&args, "clearance", 0.)?;
    if !(0.0..=1e9).contains(&clearance) {
        return Err("clearance must be between 0 and 1e9 metres".into());
    }
    if op == "find_free_space" {
        return space::place(&meshes, &args, clearance);
    }
    if op == "query_faces" {
        return features::query(part(&meshes, &arg::<String>(&args, "part")?)?, &args);
    }
    if op == "measure_between" {
        return features::measure(&meshes, &args);
    }
    if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 2_000_000 {
        return Err(
            "spatial inspection supports up to 2000000 triangles. Select fewer parts".into(),
        );
    }
    match op {
        "inspect_geometry" => {
            Ok(json!({"units":"m","parts":meshes.iter().map(|m|inspect(m)).collect::<Vec<_>>()}))
        }
        "detect_interference" => interference(&meshes, clearance, page_limit(&args)?),
        "section_view" => views::section(&meshes, &args),
        "visual_compare" => views::compare(s, args),
        "explain_model" => explain(&meshes),
        _ => Err("unknown spatial operation".into()),
    }
}
