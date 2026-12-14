//! Geometry exchange from the same world-space meshes used for GLB export.
//! Coordinates stay Y-up. OBJ uses metres, while STEP and STL use millimetres.
mod obj;
mod step;
mod stl;

use crate::model::{valid_name, Mesh};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Step,
    Obj,
    Stl,
}

impl Format {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "step" | "stp" => Some(Self::Step),
            "obj" => Some(Self::Obj),
            "stl" => Some(Self::Stl),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Obj => "obj",
            Self::Stl => "stl",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Step => "model/step",
            Self::Obj => "model/obj",
            Self::Stl => "model/stl",
        }
    }

    /// Encode self-contained geometry. Keep the scene for editing or GLB for materials.
    pub fn encode(self, meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
        if meshes.is_empty() {
            return Err("no meshes to export".into());
        }
        // Bound expansion of indexed input across the scene, as in the mesh readers.
        let mut triangles = 0;
        for mesh in meshes {
            triangles += mesh.indices.len() / 3;
            if triangles > 2_000_000 {
                return Err("geometry export exceeds 2000000 triangles".into());
            }
            if !valid_name(&mesh.name) {
                return Err("invalid part name".into());
            }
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
        match self {
            Self::Step => step::encode(meshes),
            Self::Obj => obj::encode(meshes),
            Self::Stl => stl::encode(meshes),
        }
    }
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
