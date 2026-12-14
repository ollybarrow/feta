//! Size and process limits apply equally to CLI and session requests.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub process: String,
    pub material: String,
    pub bed_mm: [f64; 3],
    pub margin_mm: f64,
    pub gap_mm: f64,
    pub scale: f64,
    pub separate: bool,
    pub copies: usize,
    pub orientation: String,
    pub repair: bool,
    pub parts: Vec<String>,
    pub layer_mm: f64,
    pub wall_mm: f64,
    pub overhang_deg: f64,
    pub supports: String,
    pub density: f64,
    pub price_kg: f64,
    // Single-extruder FDM
    pub nozzle_mm: f64,
    pub filament_mm: f64,
    pub temperature_c: u32,
    pub bed_temperature_c: u32,
    pub speed_mm_s: f64,
    pub retract_mm: f64,
    pub walls: usize,
    pub solid_layers: usize,
    pub infill_percent: f64,
    pub pattern: String,
    pub brim_mm: f64,
    pub skirt_loops: usize,
    pub raft_layers: usize,
    pub firmware: String,
    // MSLA
    pub pixels: [u32; 2],
    pub exposure_s: f64,
    pub initial_exposure_s: f64,
    pub pad: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            process: "fdm".into(),
            material: "pla".into(),
            bed_mm: [220., 220., 250.],
            margin_mm: 5.,
            gap_mm: 5.,
            scale: 1.,
            separate: false,
            copies: 1,
            orientation: "keep".into(),
            repair: false,
            parts: vec![],
            layer_mm: 0.2,
            wall_mm: 0.8,
            overhang_deg: 45.,
            supports: "none".into(),
            density: 1.24,
            price_kg: 20.,
            nozzle_mm: 0.4,
            filament_mm: 1.75,
            temperature_c: 210,
            bed_temperature_c: 60,
            speed_mm_s: 50.,
            retract_mm: 0.8,
            walls: 2,
            solid_layers: 4,
            infill_percent: 15.,
            pattern: "gyroid".into(),
            brim_mm: 0.,
            skirt_loops: 0,
            raft_layers: 0,
            firmware: "marlin2".into(),
            pixels: [1920, 1080],
            exposure_s: 3.,
            initial_exposure_s: 30.,
            pad: false,
        }
    }
}

const MATERIALS: &[(&str, f64, u32, u32, f64)] = &[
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

    pub(super) fn validate(&self) -> Result<(), String> {
        let check = |v: f64, min: f64, max: f64, field: &str| {
            if (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(format!("{field} must be {min} to {max}"))
            }
        };
        for x in self.bed_mm {
            check(x, 1., 5000., "bed_mm")?;
        }
        check(self.scale, 0.00001, 10000., "scale")?;
        check(self.margin_mm, 0., 1000., "margin_mm")?;
        check(self.gap_mm, 0., 1000., "gap_mm")?;
        check(self.copies as f64, 1., 512., "copies")?;
        check(self.density, 0.01, 25., "density")?;
        check(self.price_kg, 0., 1e6, "price_kg")?;
        check(self.wall_mm, 0.001, 5000., "wall_mm")?;
        check(self.overhang_deg, 0., 90., "overhang_deg")?;
        if !matches!(
            self.orientation.as_str(),
            "keep" | "auto" | "+x" | "-x" | "+y" | "-y" | "+z" | "-z"
        ) {
            return Err("orientation must be keep, auto or a signed axis such as -z".into());
        }
        if !matches!(self.supports.as_str(), "none" | "bed" | "everywhere") {
            return Err("supports must be none, bed or everywhere".into());
        }
        if !MATERIALS.iter().any(|x| x.0 == self.material) {
            return Err("unknown print material".into());
        }
        if !matches!(self.process.as_str(), "resin" | "fdm")
            || (self.process == "resin") != (self.material == "resin")
        {
            return Err("process must be fdm with filament or resin with resin material".into());
        }
        if self.parts.len() > 512 || self.parts.iter().any(|n| !crate::model::valid_name(n)) {
            return Err("select at most 512 named parts".into());
        }
        check(self.nozzle_mm, 0.1, 2., "nozzle_mm")?;
        check(self.filament_mm, 1., 4., "filament_mm")?;
        check(
            self.layer_mm,
            0.01,
            if self.process == "resin" {
                0.3
            } else {
                0.8 * self.nozzle_mm
            },
            "layer_mm",
        )?;
        check(self.infill_percent, 0., 100., "infill_percent")?;
        check(self.temperature_c as f64, 100., 350., "temperature_c")?;
        check(self.bed_temperature_c as f64, 0., 150., "bed_temperature_c")?;
        check(self.speed_mm_s, 1., 500., "speed_mm_s")?;
        check(self.retract_mm, 0., 25., "retract_mm")?;
        check(self.walls as f64, 1., 50., "walls")?;
        check(self.solid_layers as f64, 0., 100., "solid_layers")?;
        check(self.brim_mm, 0., 100., "brim_mm")?;
        check(self.raft_layers as f64, 0., 20., "raft_layers")?;
        check(self.skirt_loops as f64, 0., 20., "skirt_loops")?;
        if self.brim_mm > 0. && self.raft_layers > 0 {
            return Err("use either a brim or a raft".into());
        }
        if !matches!(
            self.firmware.as_str(),
            "marlin" | "marlin2" | "reprapfirmware" | "klipper"
        ) {
            return Err("unknown FDM firmware".into());
        }
        if !matches!(
            self.pattern.as_str(),
            "grid"
                | "rectilinear"
                | "gyroid"
                | "cubic"
                | "honeycomb"
                | "concentric"
                | "triangles"
                | "lightning"
        ) {
            return Err("unsupported infill pattern".into());
        }
        check(self.exposure_s, 0.1, 100., "exposure_s")?;
        check(self.initial_exposure_s, 0.1, 150., "initial_exposure_s")?;
        for n in self.pixels {
            check(n as f64, 16., 16384., "pixels")?;
        }
        if self.pixels[0] * self.pixels[1] > 64_000_000 {
            return Err("resin display exceeds 64 megapixels".into());
        }
        Ok(())
    }

    pub(super) fn clearance(&self) -> f64 {
        if self.process == "resin" {
            return if self.pad { 3. } else { 0. };
        }
        self.brim_mm.max(if self.raft_layers > 0 { 4. } else { 0. })
            + if self.skirt_loops > 0 {
                3. + self.nozzle_mm * 1.25 * self.skirt_loops as f64
            } else {
                0.
            }
    }
}
