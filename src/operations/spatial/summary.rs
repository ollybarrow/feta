use super::{bounds, Bounds, Fault, Mesh};
use crate::model::math::sub;
use serde_json::{json, Value};

pub(super) fn explain(meshes: &[&Mesh]) -> Result<Value, Fault> {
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
