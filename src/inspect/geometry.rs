mod primitive;
use super::{
    access::{idx, Accessor, Document},
    material::Surface,
    math::{Transform, V},
};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub p: V,
    pub n: V,
    pub uv: [[f32; 2]; 2],
    pub color: [f32; 4],
    pub tangent: [f32; 4],
}
pub(super) struct Tri {
    pub ids: [u32; 3],
    pub mat: usize,
    pub face: V,
    pub tangent: V,
    pub handed: f32,
}
pub(super) struct MeshNode {
    pub name: String,
    pub triangles: std::ops::Range<usize>,
}
pub(super) struct World {
    pub verts: Vec<Vertex>,
    pub tris: Vec<Tri>,
    pub surface: Surface,
    pub meshes: Vec<MeshNode>,
    pub center: V,
    pub size: f32,
}
impl World {
    pub fn open(path: &Path) -> Result<Self, String> {
        let d = Document::open(path)?;
        Self::from_doc(d)
    }
    pub fn from_doc(d: Document) -> Result<Self, String> {
        let surface = Surface::read(&d)?;
        let mut world = Self {
            verts: vec![],
            tris: vec![],
            surface,
            meshes: vec![],
            center: V::ZERO,
            size: 0.,
        };
        let nodes = d.doc["nodes"].as_array().ok_or("missing scene nodes")?;
        let mut visiting = vec![false; nodes.len()];
        let id = d.doc.get("scene").map(idx).transpose()?.unwrap_or(0);
        let roots = d.doc["scenes"][id]["nodes"]
            .as_array()
            .ok_or("missing scene roots")?;
        for root in roots {
            world.node(&d, idx(root)?, Transform::ID, &mut visiting, 0)?;
        }
        if world.tris.is_empty() {
            return Err("no renderable triangles in exported GLB".into());
        }
        let (mut lo, mut hi) = (world.verts[0].p, world.verts[0].p);
        for v in &world.verts {
            lo = lo.min(v.p);
            hi = hi.max(v.p)
        }
        world.center = (lo + hi) * 0.5;
        world.size = (hi - lo).array().into_iter().fold(0., f32::max);
        if !world.size.is_finite() || world.size < 1e-8 {
            return Err("invalid model bounds".into());
        }
        Ok(world)
    }
    fn node(
        &mut self,
        d: &Document,
        id: usize,
        parent: Transform,
        active: &mut [bool],
        depth: usize,
    ) -> Result<(), String> {
        if depth > 256 || *active.get(id).ok_or("node index out of bounds")? {
            return Err("cyclic or excessive GLB node hierarchy".into());
        }
        active[id] = true;
        let n = &d.doc["nodes"][id];
        let tr = parent.compose(Transform::node(n)?);
        if n.get("skin").is_some() || n["extensions"].get("EXT_mesh_gpu_instancing").is_some() {
            return Err("skinning and GPU instancing are unsupported in native inspection".into());
        }
        if let Some(mesh) = n.get("mesh") {
            let m = &d.doc["meshes"][idx(mesh)?];
            if m.get("weights").is_some() || n.get("weights").is_some() {
                return Err("morph weights are unsupported in native inspection".into());
            }
            let start = self.tris.len();
            for p in m["primitives"]
                .as_array()
                .ok_or("invalid mesh primitives")?
            {
                self.primitive(d, p, tr)?
            }
            let name = n["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| m["name"].as_str())
                .unwrap_or_default();
            self.meshes.push(MeshNode {
                name: name.to_owned(),
                triangles: start..self.tris.len(),
            });
        }
        for c in n["children"].as_array().into_iter().flatten() {
            self.node(d, idx(c)?, tr, active, depth + 1)?
        }
        active[id] = false;
        Ok(())
    }
}
