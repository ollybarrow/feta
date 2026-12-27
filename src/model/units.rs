//! Input units are consumed on entry. Geometry stored in a session or exported
//! as an editable scene is always in metres.
use super::{math::valid_coord, Shape};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Unit {
    #[default]
    M,
    Mm,
    Cm,
    In,
}

impl<'de> Deserialize<'de> for Unit {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "m" | "meter" | "meters" | "metre" | "metres" => Ok(Self::M),
            "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => Ok(Self::Mm),
            "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => Ok(Self::Cm),
            "in" | "inch" | "inches" => Ok(Self::In),
            _ => Err(serde::de::Error::custom("unit must be m, mm, cm or in")),
        }
    }
}

impl Unit {
    pub(crate) fn metres(self) -> f64 {
        match self {
            Self::M => 1.,
            Self::Mm => 0.001,
            Self::Cm => 0.01,
            Self::In => 0.0254,
        }
    }

    /// JSON merge patches replace arrays as a whole. Use the patch as a mask
    /// on the typed result so omitted fields retain their exact metre values.
    pub(crate) fn normalize(self, shape: &mut Shape, patch: Option<&Value>) -> Result<(), String> {
        if self == Self::M {
            return Ok(());
        }
        let supplied = |key: &str| patch.is_none_or(|p| p.get(key).is_some());
        let scale = |values: &mut [f64]| -> Result<(), String> {
            for x in values {
                let metres = *x * self.metres();
                if !valid_coord(*x) || (*x != 0. && metres == 0.) {
                    return Err("dimension outside coordinate bounds".into());
                }
                *x = metres;
            }
            Ok(())
        };
        let spline =
            |surface: &mut super::SplineSurface, mask: Option<&Value>| -> Result<(), String> {
                if mask.is_none_or(|v| v.get("grid").is_some()) {
                    for point in surface.grid.iter_mut().flatten() {
                        scale(point)?;
                    }
                }
                if mask.is_none_or(|v| v.get("tolerance").is_some()) {
                    scale(std::slice::from_mut(&mut surface.tolerance))?;
                }
                Ok(())
            };
        match shape {
            Shape::Box { center, size } => {
                if supplied("center") {
                    scale(center)?;
                }
                if supplied("size") {
                    scale(size)?;
                }
            }
            Shape::Ellipsoid { center, radii, .. } => {
                if supplied("center") {
                    scale(center)?;
                }
                if supplied("radii") {
                    scale(radii)?;
                }
            }
            Shape::Loft { rings, .. } => {
                if supplied("rings") {
                    for ring in rings {
                        scale(&mut ring.center)?;
                        scale(&mut ring.radius)?;
                    }
                }
            }
            Shape::SectionLoft(loft) => {
                if supplied("sections") {
                    for point in loft.sections.iter_mut().flatten() {
                        scale(point)?;
                    }
                }
            }
            Shape::ProfileExtrusion(spec) => spec.scale_lengths(self.metres(), patch)?,
            Shape::SplineSurface(surface) => spline(surface, patch)?,
            Shape::SplinePanel { surface, thickness } => {
                if supplied("surface") {
                    spline(surface, patch.and_then(|p| p.get("surface")))?;
                }
                if supplied("thickness") {
                    scale(std::slice::from_mut(thickness))?;
                }
            }
            Shape::Lathe(lathe) => {
                if supplied("origin") {
                    scale(&mut lathe.origin)?;
                }
                if supplied("profile") {
                    for station in &mut lathe.profile {
                        scale(station)?;
                    }
                }
            }
            Shape::RadialPattern(pattern) => {
                if supplied("origin") {
                    scale(&mut pattern.origin)?;
                }
                if supplied("shape") {
                    self.normalize(&mut pattern.shape, patch.and_then(|p| p.get("shape")))?;
                }
            }
            Shape::Mesh(mesh) => {
                if supplied("positions") {
                    for p in &mut mesh.positions {
                        scale(p)?;
                    }
                }
            }
            Shape::MeshBuffer(buffer) => {
                if supplied("origin") {
                    scale(&mut buffer.origin)?;
                }
                if supplied("offset") {
                    scale(&mut buffer.offset)?;
                }
                if supplied("data") {
                    buffer.scale_positions(self.metres())?;
                }
            }
        }
        Ok(())
    }
}
