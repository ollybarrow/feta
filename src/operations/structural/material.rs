use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// Nominal illustrative solid properties, independent of visual finishes.
const PRESETS: &[(&str, f64, f64, f64)] = &[
    ("pla", 3300., 45., 1240.),
    ("petg", 2100., 40., 1270.),
    ("abs", 2100., 35., 1040.),
    ("aluminum_6061_t6", 69000., 276., 2700.),
    ("steel_s235", 210000., 235., 7850.),
];

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Material {
    pub name: String,
    pub youngs_modulus_mpa: f64,
    pub strength_mpa: f64,
    pub density_kg_m3: f64,
}

pub(super) fn presets() -> Vec<Value> {
    PRESETS.iter().map(|(name, ..)| json!(name)).collect()
}

pub(super) fn schema() -> Value {
    json!({"oneOf":[
        {"type":"string","enum":presets()},
        {"type":"object","additionalProperties":false,
        "required":["name","youngsModulusMpa","strengthMpa","densityKgM3"],"properties":{
            "name":{"type":"string"},
            "youngsModulusMpa":{"type":"number","minimum":0.001,"maximum":1e7},
            "strengthMpa":{"type":"number","minimum":0.001,"maximum":1e6},
            "densityKgM3":{"type":"number","minimum":0.001,"maximum":1e6}
        }}
    ]})
}

impl Material {
    pub fn parse(value: Value) -> Result<Self, String> {
        if let Some(id) = value.as_str() {
            let &(_, youngs_modulus_mpa,strength_mpa,density_kg_m3) = PRESETS.iter()
                .find(|m| m.0==id).ok_or_else(||format!("unknown material {id:?}, choose a preset from {:?} or provide mechanical properties", presets()))?;
            return Ok(Self {
                name: id.into(),
                youngs_modulus_mpa,
                strength_mpa,
                density_kg_m3,
            });
        }
        if !value.is_object() {
            return Err(
                "material expects a preset name or an object of mechanical properties".into(),
            );
        }
        let m: Self = serde_json::from_value(value).map_err(|e| format!("material: {e}"))?;
        if !crate::model::valid_name(&m.name)
            || !(0.001..=1e7).contains(&m.youngs_modulus_mpa)
            || !(0.001..=1e6).contains(&m.strength_mpa)
            || !(0.001..=1e6).contains(&m.density_kg_m3)
        {
            return Err("use a valid name, youngsModulusMpa in 0.001..1e7 and strengthMpa, densityKgM3 in 0.001..1e6".into());
        }
        Ok(m)
    }
}
