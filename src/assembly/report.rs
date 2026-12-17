//! Derived assembly views and the human-readable order of operations.
use super::pose::Pose;
use crate::model::{self, math::V, Scene};
use serde_json::Value;
use std::collections::BTreeMap;

/// Explode a solved assembly without mutating its in-use position.
pub fn exploded(scene: &Scene, report: &Value) -> Result<Option<Scene>, String> {
    let mut offsets = BTreeMap::new();
    for step in report["steps"]
        .as_array()
        .ok_or("assembly report needs steps")?
    {
        let shift: V =
            serde_json::from_value(step["explode_mm"].clone()).map_err(|e| e.to_string())?;
        if shift == [0.; 3] {
            continue;
        }
        for part in step["parts"]
            .as_array()
            .ok_or("assembly step needs parts")?
        {
            let name = part.as_str().ok_or("expected part name")?;
            if offsets.insert(name, shift).is_some() {
                return Err(format!("duplicate exploded part {name:?}"));
            }
        }
    }
    if offsets.is_empty() {
        return Ok(None);
    }
    let mut result = scene.clone();
    for part in &mut result.parts {
        if let Some(shift) = offsets.remove(part.name.as_str()) {
            Pose::translate(part, shift);
            model::generate(part)?;
        }
    }
    if !offsets.is_empty() {
        return Err(format!("unknown exploded parts {:?}", offsets.keys()));
    }
    Ok(Some(result))
}

/// Render user-controlled names as escaped text, never as raw Markdown.
pub fn instructions(report: &Value) -> String {
    use std::fmt::Write;
    fn escape(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            if c.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(c);
        }
        out
    }
    let names = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(escape)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut md = format!(
        "# Assembly sequence\n\nKeep {} fixed. Move each listed set of parts together. \
         Dimensions are in millimetres.\n\n",
        names(&report["fixed"])
    );
    for (i, step) in report["steps"].as_array().into_iter().flatten().enumerate() {
        writeln!(
            md,
            "## {}. {}\n\nPlace {} relative to {}.\n",
            i + 1,
            escape(step["target"].as_str().unwrap_or_default()),
            names(&step["parts"]),
            names(&step["references"])
        )
        .unwrap();
        for item in report["mates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["step"] == i + 1)
        {
            let rule = &item["mate"];
            let name = |field: &str| escape(rule[field].as_str().unwrap_or_default());
            let mm = |field: &str| rule[field].as_f64().unwrap_or_default();
            let a = name("target");
            let b = name("reference");
            let axis = name("axis");
            let vector = |field: &str| {
                let [x, y, z] =
                    serde_json::from_value::<V>(rule[field].clone()).unwrap_or_default();
                format!("({x}, {y}, {z})")
            };
            match rule["type"].as_str() {
                Some("face") => writeln!(
                    md,
                    "- Mate {a} face {} to {b} face {} with a {} mm gap.",
                    name("face"),
                    name("against"),
                    mm("gap_mm")
                ),
                Some("concentric") => writeln!(md, "- Centre {a} on the {axis} axis through {b}."),
                Some("align") => writeln!(
                    md,
                    "- Align the centre of {a} with {b} on {axis}, offset by {} mm.",
                    mm("offset_mm")
                ),
                Some("snap") => writeln!(
                    md,
                    "- Rotate {a} by {} degrees about X, Y, Z in the frame of {b}. \
                         Snap its datum {} to {} on {b}.",
                    vector("rotation_deg"),
                    vector("at_mm"),
                    vector("reference_at_mm")
                ),
                _ => continue,
            }
            .unwrap();
        }
        md.push('\n');
    }
    md.push_str("Check the fit, clearances and insertion path before physical assembly. This sequence orders the mates by dependency.\n");
    md
}
