//! 3MF Core input. Resolve build instances in source coordinates, then rotate
//! Z-up to Y-up and scale to metres once, including transform translations.
mod package;
mod parse;
#[cfg(test)]
mod tests;

use crate::{
    model::{
        self,
        math::{add, cross, dot, scale, V},
        Indexed, Mesh, Part, Shape,
    },
    session::{MAX_PARTS, MAX_VERTICES},
};
use std::collections::{HashMap, HashSet};

const MAX_REFERENCES: usize = 32768;
const MAX_TRIANGLES: usize = 2_000_000;

pub fn read(data: &[u8]) -> Result<Vec<Mesh>, String> {
    package::model(data)
        .and_then(|xml| parse::parse(&xml))
        .and_then(|m| m.expand())
        .map_err(|e| format!("3MF: {e}"))
}

// Apply independent budgets while parsing and after instancing. A small
// component graph can otherwise expand to exponentially many objects.
#[derive(Default)]
struct Budget {
    vertices: usize,
    triangles: usize,
    references: usize,
}

impl Budget {
    fn vertices(&mut self, n: usize) -> Result<(), String> {
        self.vertices += n;
        if self.vertices > MAX_VERTICES {
            return Err(format!("exceeds {MAX_VERTICES} vertices"));
        }
        Ok(())
    }

    fn triangles(&mut self, n: usize) -> Result<(), String> {
        self.triangles += n;
        if self.triangles > MAX_TRIANGLES {
            return Err(format!("exceeds {MAX_TRIANGLES} triangles"));
        }
        Ok(())
    }

    fn reference(&mut self) -> Result<(), String> {
        self.references += 1;
        if self.references > MAX_REFERENCES {
            return Err("too many component and build references".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Transform([V; 4]);

impl Transform {
    const IDENTITY: Self = Self([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]]);

    fn determinant(self) -> f64 {
        dot(self.0[0], cross(self.0[1], self.0[2]))
    }

    fn check(self) -> Result<(), String> {
        let d = self.determinant();
        if !self.0.iter().flatten().all(|x| x.is_finite()) || !d.is_finite() || d == 0. {
            return Err("singular or non-finite transform".into());
        }
        Ok(())
    }

    fn vector(self, [x, y, z]: V) -> V {
        let [u, v, w, _] = self.0;
        add(add(scale(u, x), scale(v, y)), scale(w, z))
    }

    fn point(self, p: V) -> V {
        add(self.vector(p), self.0[3])
    }

    // 3MF uses row vectors. Each child transform precedes its parent.
    fn then(self, parent: Self) -> Self {
        let [u, v, w, t] = self.0;
        Self([
            parent.vector(u),
            parent.vector(v),
            parent.vector(w),
            parent.point(t),
        ])
    }
}

struct Instance {
    object: u32,
    transform: Transform,
}

struct Triangle {
    vertex: [u32; 3],
    palette: u32,
    colors: [u32; 3],
}

#[derive(Default)]
struct Object {
    name: String,
    default: (u32, u32),
    has_body: bool,
    points: Vec<V>,
    triangles: Vec<Triangle>,
    components: Vec<Instance>,
}

#[derive(Default)]
struct Model {
    unit: f64,
    palettes: HashMap<u32, Vec<[f32; 4]>>,
    objects: HashMap<u32, Object>,
    build: Vec<Instance>,
}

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
    fn expand(&self) -> Result<Vec<Mesh>, String> {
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
