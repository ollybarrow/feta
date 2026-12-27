//! Editable scenes and generation of closed, indexed triangle meshes.
mod buffer;
mod extrusion;
pub(crate) use extrusion::Pocket;
pub use extrusion::{Contour, Plane, ProfileExtrusion};
pub(crate) mod caps;
mod finish;
pub use buffer::MeshBuffer;
pub use finish::{material, Detail, Preset};
mod indexed;
mod lathe;
pub(crate) mod loft;
pub(crate) mod math;
mod pattern;
mod primitives;
pub mod project;
mod sections;
mod sets;
pub(crate) use sets::Sets;
mod shapes;
pub(crate) mod spline;
pub use spline::SplineSurface;
pub(crate) mod surface;
mod tangents;
mod types;
mod units;
pub use tangents::tangents;
pub(crate) use units::Unit;
mod wire;

use math::{cross, sub, V};
pub use shapes::{Indexed, Lathe, Pattern, Sections};
pub use surface::{AlphaMode, Surface};
pub use types::{parse_color, valid_name, Part, Ring, Scene, Shape};

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub color: [f32; 4],
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub surface: Surface,
    pub texcoords: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub tangents: Vec<[f32; 4]>,
}

impl Mesh {
    fn reserve(&mut self, vertices: usize, indices: usize) {
        self.positions.reserve(vertices);
        self.normals.reserve(vertices);
        self.indices.reserve(indices);
    }

    fn vertex(&mut self, point: V, normal: V) -> u32 {
        let index = self.positions.len() as u32;
        self.positions.push(point.map(|x| x as f32));
        self.normals.push(normal.map(|x| x as f32));
        index
    }

    fn connect(&mut self, first: usize, next: usize, segments: usize) {
        for j in 0..segments {
            let k = (j + 1) % segments;
            let [a, b, c, d] = [first + j, first + k, next + k, next + j].map(|i| i as u32);
            self.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    fn face_vector(&self, triangle: &[u32]) -> V {
        let p = |i: usize| self.positions[triangle[i] as usize].map(f64::from);
        cross(sub(p(1), p(0)), sub(p(2), p(0)))
    }
}

pub fn generate(part: &Part) -> Result<Mesh, String> {
    let mut mesh = Mesh {
        name: part.name.clone(),
        color: parse_color(part.color.as_deref())?,
        surface: part.material.clone().unwrap_or_default(),
        ..Default::default()
    };
    let generate_shape = || format!("part {:?}", part.name);
    generate_shape_into(&mut mesh, &part.shape, 0)
        .map_err(|message| format!("{}: {message}", generate_shape()))?;
    for (i, triangle) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if mesh.face_vector(triangle) == [0.0; 3] {
            return Err(format!(
                "{}: triangle {i} collapsed at float32 precision",
                generate_shape()
            ));
        }
    }
    finish::apply(&mut mesh, part.color.is_some())?;
    surface::finish(&mut mesh)?;
    Ok(mesh)
}

fn generate_shape_into(mesh: &mut Mesh, shape: &Shape, depth: usize) -> Result<(), String> {
    match shape {
        Shape::ProfileExtrusion(spec) => extrusion::build(mesh, spec),
        Shape::SplineSurface(spec) => spline::build(mesh, spec),
        Shape::SplinePanel { surface, thickness } => {
            spline::panel::build(mesh, surface, *thickness)
        }
        Shape::MeshBuffer(b) => indexed::build(mesh, &b.expand()?),
        Shape::Mesh(spec) => indexed::build(mesh, spec),
        Shape::SectionLoft(spec) => sections::build(mesh, spec),
        Shape::Lathe(spec) => lathe::build(mesh, spec),
        Shape::RadialPattern(spec) => pattern::build(mesh, spec, depth),
        Shape::Box { center, size } => primitives::make_box(mesh, *center, *size),
        Shape::Ellipsoid {
            center,
            radii,
            segments,
        } => primitives::ellipsoid(mesh, *center, *radii, segments.unwrap_or(16)),
        Shape::Loft { rings, segments } => loft::sweep(mesh, rings, segments.unwrap_or(16)),
    }
}
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod tests;
