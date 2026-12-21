use super::{raster, Frame};

impl Frame<'_> {
    /// One frontmost eligible part per pixel, shared by callouts and data layers.
    pub(super) fn visible(
        &self,
        size: [usize; 2],
        mut visit: impl FnMut(usize, usize, raster::Hit, f32),
    ) {
        let mut owner = vec![0u32; self.world.tris.len()];
        for (i, mesh) in self.world.meshes.iter().enumerate() {
            owner[mesh.triangles.clone()].fill(i as u32);
        }
        let (_, depths, hits) = raster::project(self.world, self.camera, size, None);
        for (i, hit) in hits.into_iter().enumerate() {
            if hit.tri != u32::MAX {
                visit(i, owner[hit.tri as usize] as usize, hit, depths[i]);
            }
        }
    }
}
