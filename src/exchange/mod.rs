//! Geometry exchange from the same world-space meshes used for GLB export.
//! See docs/exports.md for units and axis conventions in each format.
mod archive;
mod fbx;
pub(crate) use fbx::animated as animated_fbx;
mod iges;
mod obj;
mod ply;
mod step;
mod stl;
mod three_mf;
mod topology;
mod usdz;

use crate::model::{valid_name, Mesh};

// Material and vertex colours are linear in Feta. Colour channels, unlike
// opacity, use the sRGB transfer function on export to byte colour formats.
fn rgba8([r, g, b, a]: [f32; 4]) -> [u8; 4] {
    fn srgb(x: f32) -> u8 {
        let c = if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        };
        (c * 255.).round() as u8
    }
    [srgb(r), srgb(g), srgb(b), (a * 255.).round() as u8]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Step,
    Obj,
    Stl,
    Iges,
    Pdf,
    Svg,
    Dxf,
    ThreeMf,
    Fbx,
    Usdz,
    Ply,
}

/// Bound expansion of indexed input across all parts, including animated FBX.
pub(crate) fn check_size(meshes: &[&Mesh]) -> Result<(), String> {
    if meshes.iter().map(|m| m.indices.len() / 3).sum::<usize>() > 2_000_000 {
        return Err("geometry export exceeds 2000000 triangles".into());
    }
    Ok(())
}

impl Format {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "step" | "stp" => Some(Self::Step),
            "obj" => Some(Self::Obj),
            "stl" => Some(Self::Stl),
            "iges" | "igs" => Some(Self::Iges),
            "ply" => Some(Self::Ply),
            "usdz" => Some(Self::Usdz),
            "fbx" => Some(Self::Fbx),
            "3mf" => Some(Self::ThreeMf),
            "dxf" => Some(Self::Dxf),
            "svg" => Some(Self::Svg),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Obj => "obj",
            Self::Stl => "stl",
            Self::Iges => "iges",
            Self::Pdf => "pdf",
            Self::Svg => "svg",
            Self::Dxf => "dxf",
            Self::ThreeMf => "3mf",
            Self::Fbx => "fbx",
            Self::Usdz => "usdz",
            Self::Ply => "ply",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Step => "model/step",
            Self::Obj => "model/obj",
            Self::Stl => "model/stl",
            Self::Iges => "model/iges",
            Self::Pdf => "application/pdf",
            Self::Svg => "image/svg+xml",
            Self::Dxf => "image/vnd.dxf",
            Self::ThreeMf => "model/3mf",
            Self::Fbx => "application/octet-stream",
            Self::Usdz => "model/vnd.usdz+zip",
            Self::Ply => "application/octet-stream",
        }
    }

    /// Encode self-contained geometry. Keep the scene for editing or GLB for materials.
    pub fn encode(self, meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
        validate(meshes)?;
        match self {
            Self::Step => step::encode(meshes),
            Self::Obj => obj::encode(meshes),
            Self::Stl => stl::encode(meshes),
            Self::Iges => iges::encode(meshes),
            Self::Pdf => crate::drawing::encode(meshes, "pdf", "sheet", None),
            Self::Svg => crate::drawing::encode(meshes, "svg", "sheet", None),
            Self::Dxf => crate::drawing::encode(meshes, "dxf", "front", None),
            Self::ThreeMf => three_mf::encode(meshes),
            Self::Fbx => fbx::encode(meshes),
            Self::Usdz => usdz::encode(meshes),
            Self::Ply => ply::encode(meshes),
        }
    }
}

/// Emit each independently placed group as a separate 3MF build item.
pub(crate) fn plate_3mf(meshes: &[&Mesh], group_size: usize) -> Result<Vec<u8>, String> {
    validate(meshes)?;
    three_mf::grouped(meshes, group_size)
}

fn validate(meshes: &[&Mesh]) -> Result<(), String> {
    if meshes.is_empty() {
        return Err("no meshes to export".into());
    }
    check_size(meshes)?;
    for mesh in meshes {
        if !valid_name(&mesh.name) {
            return Err("invalid part name".into());
        }
        if !mesh.color.iter().all(|v| (0.0..=1.0).contains(v))
            || (!mesh.normals.is_empty()
                && (mesh.normals.len() != mesh.positions.len()
                    || !mesh.normals.iter().flatten().all(|v| v.is_finite())))
        {
            return Err(format!("part {:?}: invalid colour or normals", mesh.name));
        }
        crate::model::surface::check(mesh).map_err(|e| format!("part {:?}: {e}", mesh.name))?;
        if mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.positions.len())
            || !mesh.positions.iter().flatten().all(|v| v.is_finite())
        {
            return Err(format!(
                "part {:?}: expected finite positions and valid triangle indices",
                mesh.name
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_missing_and_invalid_geometry() {
        for format in [Format::Step, Format::Stl, Format::Obj] {
            assert!(format.encode(&[]).is_err());
            let mut m = Mesh {
                name: "plane".into(),
                positions: vec![[0.; 3]; 3],
                ..Default::default()
            };
            for indices in [vec![], vec![0, 1], vec![0, 1, 3]] {
                m.indices = indices;
                assert!(format.encode(&[&m]).is_err());
            }
            m.indices = vec![0, 1, 2];
            m.positions[0][0] = f32::NAN;
            assert!(format.encode(&[&m]).is_err());
        }
    }
}
