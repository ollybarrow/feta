use crate::{
    model::{parse_color, valid_name},
    session::MAX_PARTS,
};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Variant {
    pub name: String,
    pub changes: Vec<Change>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub parts: Vec<String>,
    #[serde(default, deserialize_with = "provided")]
    color: Option<String>,
    #[serde(default, deserialize_with = "provided")]
    metallic: Option<f64>,
    #[serde(default, deserialize_with = "provided")]
    roughness: Option<f64>,
}

// Omitted factors inherit the base material. Explicit null is an invalid edit.
fn provided<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

pub(super) fn parse(value: &Value) -> Result<Vec<Variant>, String> {
    // Serde also accepts positional sequences for structs. The public plan
    // schema uses named fields at every level, including individual changes.
    let variants = value["variants"]
        .as_array()
        .ok_or("expected a looks object with variants")?;
    for variant in variants {
        let changes = variant["changes"]
            .as_array()
            .ok_or("expected a variant object with changes")?;
        if !changes.iter().all(Value::is_object) {
            return Err("expected a material change object".into());
        }
    }
    let plan = Plan::deserialize(value).map_err(|e| format!("invalid looks plan: {e}"))?;
    if !(1..=32).contains(&plan.variants.len()) {
        return Err("looks needs 1..32 variants".into());
    }
    let mut names = HashSet::new();
    for v in &plan.variants {
        if !valid_name(&v.name) || !names.insert(&v.name) {
            return Err(format!("invalid or duplicate variant name {:?}", v.name));
        }
        if !(1..=MAX_PARTS).contains(&v.changes.len()) {
            return Err(format!("variant {:?} needs 1..{MAX_PARTS} changes", v.name));
        }
        let mut parts = HashSet::new();
        for edit in &v.changes {
            if !(1..=MAX_PARTS).contains(&edit.parts.len()) {
                return Err(format!("each change needs 1..{MAX_PARTS} parts"));
            }
            for part in &edit.parts {
                if !valid_name(part) || !parts.insert(part) {
                    return Err(format!(
                        "invalid or repeated part {part:?} in variant {:?}",
                        v.name
                    ));
                }
            }
            if edit.color.is_none() && edit.metallic.is_none() && edit.roughness.is_none() {
                return Err("a change needs color, metallic or roughness".into());
            }
            for factor in [edit.metallic, edit.roughness].into_iter().flatten() {
                if !(0.0..=1.0).contains(&factor) {
                    return Err("metallic and roughness must be in 0..1".into());
                }
            }
        }
    }
    Ok(plan.variants)
}

impl Change {
    pub fn apply(&self, mut material: Value) -> Result<Value, String> {
        let pbr = &mut material["pbrMetallicRoughness"];
        if let Some(color) = &self.color {
            let [r, g, b, _] = parse_color(Some(color))?;
            let alpha = &pbr["baseColorFactor"][3];
            pbr["baseColorFactor"] = json!([r, g, b, alpha]);
        }
        if let Some(metallic) = self.metallic {
            pbr["metallicFactor"] = json!(metallic);
        }
        if let Some(roughness) = self.roughness {
            pbr["roughnessFactor"] = json!(roughness);
        }
        Ok(material)
    }
}
