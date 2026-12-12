//! Resolve named finishes when tessellating. The editable part keeps only
//! authored overrides, so changing a preset never retains its old defaults.
mod maps;
mod pattern;
mod projection;
mod weathering;
use super::{parse_color, Mesh, Surface};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    BrushedAluminium,
    BritishRacingGreen,
    WornBrownLeather,
    PolishedCopper,
    CarbonFibre,
    TyreRubber,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", default, deny_unknown_fields)]
pub struct Detail {
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub scratches: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub edge_wear: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub fingerprints: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub paint: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub fabric: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub machining: Option<f32>,
    #[serde(
        deserialize_with = "super::wire::supplied",
        skip_serializing_if = "Option::is_none"
    )]
    pub dirt: Option<f32>,
    pub seed: u32,
}

/// Start an editable material from a preset name using the scene vocabulary.
///
/// ```
/// use feta::model::material;
/// let mut paint = material("british_racing_green")?;
/// paint.clearcoat_roughness = Some(0.2);
/// assert_eq!(paint.factors(), [0.17, 0.34, 1.0, 0.2]);
/// # Ok::<(), String>(())
/// ```
pub fn material(name: &str) -> Result<Surface, String> {
    let value = serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name);
    let preset = Preset::deserialize(value).map_err(|err| err.to_string())?;
    Ok(Surface {
        preset: Some(preset),
        ..Surface::default()
    })
}

impl Preset {
    fn properties(self) -> (&'static str, [f32; 4]) {
        match self {
            Self::BrushedAluminium => ("#DBDFE2", [0.99, 0.46, 0., 0.]),
            Self::BritishRacingGreen => ("#064636", [0.17, 0.34, 1., 0.09]),
            Self::WornBrownLeather => ("#844628", [0., 0.71, 0., 0.]),
            Self::PolishedCopper => ("#F1AA81", [1., 0.2, 0., 0.]),
            Self::CarbonFibre => ("#575B62", [0.32, 0.45, 0.8, 0.14]),
            Self::TyreRubber => ("#333234", [0., 0.92, 0., 0.]),
        }
    }
}

impl Surface {
    /// Linear glTF metallic, roughness, clearcoat and clearcoat roughness factors.
    pub fn factors(&self) -> [f32; 4] {
        let defaults = self.preset.map_or([0., 1., 0., 0.], |p| p.properties().1);
        let overrides = [
            self.metallic,
            self.roughness,
            self.clearcoat,
            self.clearcoat_roughness,
        ];
        std::array::from_fn(|i| overrides[i].unwrap_or(defaults[i]))
    }
}

impl Detail {
    fn resolve(self, preset: Option<Preset>) -> Result<[f32; 7], String> {
        use Preset::*;
        // scratches, edge wear, fingerprints, paint, fabric, machining, dirt
        let defaults = match preset {
            Some(BrushedAluminium) => [0.18, 0., 0., 0., 0., 0.85, 0.],
            Some(BritishRacingGreen) => [0., 0., 0., 0.035, 0., 0., 0.],
            Some(WornBrownLeather) => [0.38, 0., 0., 0., 0., 0., 0.24],
            Some(CarbonFibre) => [0., 0., 0., 0., 0.95, 0., 0.],
            Some(PolishedCopper) => [0.11, 0., 0.12, 0., 0., 0., 0.],
            Some(TyreRubber) => [0., 0., 0., 0.22, 0., 0., 0.09],
            None => [0.; 7],
        };
        let overrides = [
            self.scratches,
            self.edge_wear,
            self.fingerprints,
            self.paint,
            self.fabric,
            self.machining,
            self.dirt,
        ];
        let result: [f32; 7] = std::array::from_fn(|i| overrides[i].unwrap_or(defaults[i]));
        if result.iter().any(|x| !(0.0..=1.0).contains(x)) {
            return Err("material detail strengths must be between 0 and 1".into());
        }
        Ok(result)
    }
}

pub(super) fn apply(mesh: &mut Mesh, has_color: bool) -> Result<(), String> {
    let preset = mesh.surface.preset;
    if preset.is_none() && mesh.surface.detail.is_none() {
        return Ok(());
    }
    if let Some(p) = preset.filter(|_| !has_color) {
        mesh.color = parse_color(Some(p.properties().0))?;
    }
    let detail = mesh.surface.detail.unwrap_or_default();
    let factors = detail.resolve(preset)?;
    let textured = factors.iter().any(|&f| f > 0.) || preset == Some(Preset::WornBrownLeather);
    if !textured && mesh.surface.textures().iter().all(Option::is_none) {
        return Ok(());
    }
    if mesh.texcoords.is_empty() {
        projection::uv(mesh)?;
    }
    if factors[6] > 0. {
        weathering::dust(mesh, factors[6]);
    }
    if textured && mesh.surface.textures().iter().any(Option::is_none) {
        let edges = if factors[1] > 0. {
            weathering::edges(mesh)?
        } else {
            Vec::new()
        };
        let maps = maps::generate(preset, detail.seed, factors, edges)?;
        let current = mesh.surface.textures();
        mesh.surface.generated =
            std::array::from_fn(|i| current[i].is_none().then(|| maps[i].clone()));
    }
    Ok(())
}
