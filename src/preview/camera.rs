use crate::model::Mesh;

type Vector = [f64; 3];

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: Vector) -> Vector {
    let length = dot(v, v).sqrt();
    v.map(|x| x / length)
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub x: f64,
    pub y: f64,
    pub depth: f64,
    pub light: f64,
}

pub(super) struct Camera {
    right: Vector,
    up: Vector,
    eye: Vector,
}

pub(super) struct Bounds {
    min: [f64; 2],
    max: [f64; 2],
}

impl Camera {
    pub fn new(view: &str) -> Result<Self, String> {
        let up = [0., 1., 0.];
        let (eye, up) = match view {
            "front" => ([0., 0., 1.], up),
            "side" => ([1., 0., 0.], up),
            "top" => ([0., 1., 0.], [0., 0., -1.]),
            "iso" => (unit([1., 1., 1.]), up),
            _ => {
                return Err(format!(
                    "unknown view {view:?} (choose iso, front, side, or top)"
                ))
            }
        };
        let right = unit(cross(up, eye));
        Ok(Self {
            right,
            up: cross(eye, right),
            eye,
        })
    }

    pub fn project(&self, mesh: &Mesh, bounds: &mut Bounds) -> Result<Vec<Vertex>, String> {
        if mesh.positions.len() < 3 || mesh.normals.len() != mesh.positions.len() {
            return Err("expected at least three positions and matching normals".into());
        }
        if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3) {
            return Err("expected indexed triangles".into());
        }
        if let Some(index) = mesh
            .indices
            .iter()
            .find(|&&i| i as usize >= mesh.positions.len())
        {
            return Err(format!("index {index} is outside the vertex array"));
        }
        let mut vertices = Vec::with_capacity(mesh.positions.len());
        for (i, (point, normal)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
            let p = point.map(f64::from);
            let n = normal.map(f64::from);
            if !dot(p, p).is_finite() || !dot(n, n).is_finite() || dot(n, n) == 0. {
                return Err(format!("vertex {i} has an invalid position or normal"));
            }
            let n = unit(n);
            let (x, y) = (dot(p, self.right), dot(p, self.up));
            let diffuse =
                -0.4 * dot(n, self.right) + 0.7 * dot(n, self.up) + 0.59 * dot(n, self.eye);
            vertices.push(Vertex {
                x,
                y,
                depth: dot(p, self.eye),
                light: 0.42 + 0.58 * diffuse.max(0.),
            });
            for (axis, value) in [x, y].into_iter().enumerate() {
                bounds.min[axis] = bounds.min[axis].min(value);
                bounds.max[axis] = bounds.max[axis].max(value);
            }
        }
        Ok(vertices)
    }
}

impl Bounds {
    pub fn new() -> Self {
        Self {
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        }
    }

    pub fn fit(&self, parts: &mut [Vec<Vertex>], size: usize) -> Result<(), String> {
        let span = (self.max[0] - self.min[0]).max(self.max[1] - self.min[1]);
        if span == 0. {
            return Err("model has no visible extent in this view".into());
        }
        let scale = 0.88 * size as f64 / span;
        let cx = (self.min[0] + self.max[0]) / 2.;
        let cy = (self.min[1] + self.max[1]) / 2.;
        for vertex in parts.iter_mut().flatten() {
            vertex.x = size as f64 / 2. + (vertex.x - cx) * scale;
            vertex.y = size as f64 / 2. - (vertex.y - cy) * scale;
        }
        Ok(())
    }
}
