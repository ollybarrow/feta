//! Size and process limits apply equally to CLI and session requests.
mod presets;

pub use presets::profiles;
use serde::{Deserialize, Serialize};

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

impl Settings {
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
        if !presets::MATERIALS.iter().any(|x| x.0 == self.material) {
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
