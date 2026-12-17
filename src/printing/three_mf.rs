//! 3MF Core input. Resolve build instances in source coordinates, then rotate
//! Z-up to Y-up and scale to metres once, including transform translations.
mod attributes;
mod build;
mod package;
mod parse;
#[cfg(test)]
mod tests;

use crate::{
    model::{
        math::{add, cross, dot, scale, V},
        Mesh,
    },
    session::MAX_VERTICES,
};
use std::collections::HashMap;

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
