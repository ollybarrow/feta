//! Build named process profiles and apply user options before validation.
use super::Settings;
use serde_json::{json, Value};

pub(super) const MATERIALS: &[(&str, f64, u32, u32, f64)] = &[
    ("pla", 1.24, 210, 60, 50.),
    ("petg", 1.27, 235, 80, 40.),
    ("abs", 1.04, 245, 100, 45.),
    ("asa", 1.07, 250, 100, 45.),
    ("tpu", 1.21, 220, 45, 22.),
    ("nylon", 1.14, 255, 80, 35.),
    ("resin", 1.1, 0, 0, 0.),
];
const PRESETS: &[&str] = &["standard", "draft", "fine", "strong", "resin"];

pub fn profiles() -> Value {
    let mut entries = serde_json::Map::new();
    for preset in PRESETS {
        entries.insert(
            (*preset).into(),
            Settings::resolve(json!({"preset":preset}))
                .unwrap()
                .profile(),
        );
    }
    let materials: Vec<_> = MATERIALS
        .iter()
        .map(|&(name, d, t, b, s)| {
            if name == "resin" {
                return json!({"material":name, "density":d});
            }
            json!({
                "material":name,"density":d,"temperature_c":t,"bed_temperature_c":b,"speed_mm_s":s
            })
        })
        .collect();
    json!({"presets":entries,"materials":materials,"guide":"docs/printing.md"})
}

const FILAMENT_OPTIONS: &[&str] = &[
    "nozzle_mm",
    "filament_mm",
    "temperature_c",
    "bed_temperature_c",
    "speed_mm_s",
    "retract_mm",
    "walls",
    "solid_layers",
    "infill_percent",
    "pattern",
    "brim_mm",
    "skirt_loops",
    "raft_layers",
    "firmware",
];
const RESIN_OPTIONS: &[&str] = &["pixels", "exposure_s", "initial_exposure_s", "pad"];

impl Settings {
    fn inactive(&self) -> &'static [&'static str] {
        if self.process == "resin" {
            FILAMENT_OPTIONS
        } else {
            RESIN_OPTIONS
        }
    }

    /// Save only settings relevant to the selected printing process.
    pub fn profile(&self) -> Value {
        let mut result = json!(self);
        result
            .as_object_mut()
            .unwrap()
            .retain(|k, _| !self.inactive().contains(&k.as_str()));
        result
    }

    pub fn resolve(options: Value) -> Result<Self, String> {
        let Value::Object(mut opts) = options else {
            return Err("print settings must be a JSON object".into());
        };
        let preset = opts.remove("preset").unwrap_or(json!("standard"));
        let preset = preset
            .as_str()
            .filter(|p| PRESETS.contains(p))
            .ok_or("preset must be standard, draft, fine, strong or resin")?;
        let mut base = Self::default();
        match preset {
            "draft" => {
                base.layer_mm = 0.28;
                base.infill_percent = 10.;
                base.solid_layers = 3;
            }
            "fine" => {
                base.layer_mm = 0.12;
                base.solid_layers = 7;
            }
            "strong" => {
                base.walls = 4;
                base.infill_percent = 40.;
                base.solid_layers = 6;
            }
            _ => (),
        }
        let wants_resin = preset == "resin" || opts.get("process") == Some(&json!("resin"));
        let material =
            opts.remove("material")
                .unwrap_or(json!(if wants_resin { "resin" } else { "pla" }));
        let material = material
            .as_str()
            .ok_or("expected a material name")?
            .to_ascii_lowercase();
        let &(_, density, temperature, bed, speed) = MATERIALS
            .iter()
            .find(|i| i.0 == material)
            .ok_or("unknown print material, see feta print profiles")?;
        base.material = material;
        base.density = density;
        if base.material == "resin" {
            if !matches!(preset, "standard" | "resin") {
                return Err("select the resin preset for resin".into());
            }
            base.process = "resin".into();
            base.bed_mm = [120., 67.5, 150.];
            base.layer_mm = 0.05;
            base.price_kg = 35.;
            base.infill_percent = 100.;
        } else {
            if wants_resin {
                return Err("resin printing requires resin material".into());
            }
            base.temperature_c = temperature;
            base.bed_temperature_c = bed;
            base.speed_mm_s = speed;
        }
        for field in base.inactive() {
            if opts.contains_key(*field) {
                return Err(format!(
                    "{field} does not apply to {} printing",
                    base.process
                ));
            }
        }
        let mut values = json!(base);
        values.as_object_mut().unwrap().extend(opts);
        let mut settings: Self =
            serde_json::from_value(values).map_err(|e| format!("print profile: {e}"))?;
        settings.validate()?;
        if settings.process == "fdm" && settings.infill_percent == 100. {
            settings.pattern = "rectilinear".into();
        }
        Ok(settings)
    }
}
