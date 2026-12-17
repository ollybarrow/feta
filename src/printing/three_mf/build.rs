//! Expand build items into independent meshes, applying accumulated transforms.
use super::{Budget, Instance, Model, Object, Transform};
use crate::{
    model::{self, math::scale, Indexed, Mesh, Part, Shape},
    session::MAX_PARTS,
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct Build {
    budget: Budget,
    path: Vec<u32>,
    names: HashSet<String>,
    meshes: Vec<Mesh>,
}

impl Build {
    fn name(&mut self, name: &str, id: u32) -> String {
        let base = if model::valid_name(name) {
            name.to_owned()
        } else {
            format!("object_{id}")
        };
        let mut name = base.clone();
        let mut n = 1;
        while !self.names.insert(name.clone()) {
            n += 1;
            let suffix = format!(" ({n})");
            name.clone_from(&base);
            while name.len() + suffix.len() > 128 {
                name.pop();
            }
            name.push_str(&suffix);
        }
        name
    }
}

impl Model {
    pub(super) fn expand(&self) -> Result<Vec<Mesh>, String> {
        let mut build = Build::default();
        for item in &self.build {
            self.place(item, Transform::IDENTITY, &mut build)?;
        }
        Ok(build.meshes)
    }

    fn place(&self, item: &Instance, parent: Transform, build: &mut Build) -> Result<(), String> {
        build.budget.reference()?;
        if build.path.len() >= 64 || build.path.contains(&item.object) {
            return Err("cyclic or excessively deep component graph".into());
        }
        let object = self
            .objects
            .get(&item.object)
            .ok_or_else(|| format!("missing object {}", item.object))?;
        let world = item.transform.then(parent);
        world.check()?;
        if object.components.is_empty() {
            if build.meshes.len() >= MAX_PARTS {
                return Err(format!("build exceeds {MAX_PARTS} parts"));
            }
            let name = build.name(&object.name, item.object);
            let mesh = self.mesh(object, name, world, &mut build.budget)?;
            build.meshes.push(mesh);
        } else {
            build.path.push(item.object);
            for child in &object.components {
                self.place(child, world, build)?;
            }
            build.path.pop();
        }
        Ok(())
    }

    fn mesh(
        &self,
        object: &Object,
        name: String,
        world: Transform,
        budget: &mut Budget,
    ) -> Result<Mesh, String> {
        budget.triangles(object.triangles.len())?;
        let mirrored = world.determinant() < 0.;
        let default_color = model::parse_color(None)?;
        let mut positions = Vec::new();
        let mut indices = Vec::with_capacity(object.triangles.len() * 3);
        let mut colors = Vec::new();
        // 3MF properties attach to triangle corners. Split only vertices that
        // straddle a color boundary, charging those splits to the build limit.
        let mut remap = HashMap::new();
        for tri in &object.triangles {
            let mut face = [0; 3];
            for (i, corner) in face.iter_mut().enumerate() {
                let v = tri.vertex[i];
                let index = tri.colors[i];
                let key = (v, tri.palette, index);
                if let Some(&existing) = remap.get(&key) {
                    *corner = existing;
                    continue;
                }
                budget.vertices(1)?;
                let color = if tri.palette == 0 {
                    default_color
                } else {
                    *self
                        .palettes
                        .get(&tri.palette)
                        .and_then(|p| p.get(index as usize))
                        .ok_or("missing color group or invalid color index")?
                };
                let [x, y, z] = world.point(object.points[v as usize]);
                *corner = positions.len() as u32;
                remap.insert(key, *corner);
                positions.push(scale([x, z, -y], self.unit));
                colors.push(color);
            }
            if mirrored {
                face.swap(1, 2);
            }
            indices.extend(face);
        }
        let uniform = colors.iter().all(|c| *c == colors[0]);
        let color = if uniform { colors[0] } else { [1.; 4] };
        let mut mesh = model::generate(&Part {
            name,
            color: None,
            material: None,
            shape: Shape::Mesh(Indexed {
                positions,
                indices,
                normals: None,
                texcoords: None,
                colors: (!uniform).then_some(colors),
            }),
        })?;
        mesh.color = color;
        mesh.surface.opacity = color[3];
        Ok(mesh)
    }
}
