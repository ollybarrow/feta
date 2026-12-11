use super::geometry::World;
use serde::Serialize;
use std::path::Path;

/// Axis-aligned world bounds for a single mesh node in the active scene.
#[derive(Clone, Debug, Serialize)]
pub struct PartBounds {
    pub name: String,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Measure the transformed triangles in a GLB, without relying on accessor extrema.
/// Instances with the same name remain separate, in scene traversal order.
pub fn part_bounds(path: &Path) -> Result<Vec<PartBounds>, String> {
    measure(&World::open(path)?)
}

pub(super) fn measure(world: &World) -> Result<Vec<PartBounds>, String> {
    let mut parts = Vec::with_capacity(world.meshes.len());
    for mesh in &world.meshes {
        let mut points = world.tris[mesh.triangles.clone()]
            .iter()
            .filter(|t| t.face.dot(t.face) > 0.)
            .flat_map(|t| t.ids)
            .map(|id| world.verts[id as usize].p);
        let first = points
            .next()
            .ok_or_else(|| format!("mesh {:?} has no non-degenerate triangles", mesh.name))?;
        let (mut min, mut max) = (first, first);
        for p in points {
            min = min.min(p);
            max = max.max(p);
        }
        parts.push(PartBounds {
            name: mesh.name.clone(),
            min: min.array(),
            max: max.array(),
        });
    }
    Ok(parts)
}
