//! Error of placing a vertex at the end of an edge, measured against all
//! planes inherited from the original mesh. Open edges contribute a second
//! perpendicular plane to discourage changes to the outline.
use super::{Edge, Fan};
use crate::model::Mesh;

pub(super) type Point = [f64; 3];

pub(super) fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(super) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
#[derive(Clone, Copy, Default)]
pub(super) struct Quadric {
    coeff: [f64; 10],
    weight: f64,
}

impl Quadric {
    fn plane(&mut self, point: Point, normal: Point, weight: f64) {
        let length = dot(normal, normal).sqrt();
        if length == 0. {
            return;
        }
        let unit = normal.map(|x| x / length);
        let [x, y, z] = unit;
        let w = -dot(unit, point);
        let plane = [
            x * x,
            2. * x * y,
            2. * x * z,
            2. * x * w,
            y * y,
            2. * y * z,
            2. * y * w,
            z * z,
            2. * z * w,
            w * w,
        ];
        for (value, component) in self.coeff.iter_mut().zip(plane) {
            *value += component * weight;
        }
        self.weight += weight;
    }
    pub fn add(&mut self, other: Self) {
        for (v, w) in self.coeff.iter_mut().zip(other.coeff) {
            *v += w;
        }
        self.weight += other.weight;
    }

    pub fn error(self, [x, y, z]: Point) -> f64 {
        let [a, b, c, d, e, f, g, h, i, j] = self.coeff;
        let sum = x * (a * x + b * y + c * z + d) + y * (e * y + f * z + g) + z * (h * z + i) + j;
        sum.max(0.) / self.weight.max(1.)
    }

    pub fn build(points: &[Point], fan: &[Fan]) -> Vec<Self> {
        let mut values = vec![Self::default(); points.len()];
        for (i, r) in fan.iter().enumerate() {
            let p = points[i];
            for &Edge(a, b) in r {
                let x = sub(points[a], p);
                let y = sub(points[b], p);
                let normal = cross(x, y);
                values[i].plane(p, normal, 1.);
                if r.len() > 64 {
                    continue;
                }
                if !r.iter().any(|e| e.1 == a) {
                    let boundary = cross(x, normal);
                    values[i].plane(p, boundary, 12.);
                    values[a].plane(p, boundary, 12.);
                }
            }
        }
        values
    }
}

pub(super) fn cost(mesh: &Mesh, i: usize, j: usize, edge: Point, tol: f64) -> f64 {
    let n = mesh.normals[i].map(f64::from);
    let m = mesh.normals[j].map(f64::from);
    let difference = (1. - dot(n, m)).clamp(0., 2.);
    let length2 = dot(edge, edge);
    let color = if mesh.colors.is_empty() {
        0.
    } else {
        let [p, q] = [i, j].map(|x| mesh.colors[x]);
        (0..4).map(|k| f64::from(p[k] - q[k]).powi(2)).sum::<f64>()
    };
    length2 * (0.0001 + 0.01 * difference * difference) + tol * (0.018 * difference + 0.035 * color)
}
