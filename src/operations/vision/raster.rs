//! Project each triangle once. At each pixel we count one projected hit per
//! mesh before resolving occlusion using the nearest depth of all meshes.
use super::Result;
use crate::{
    inspect::image::Image,
    model::{
        math::{add, cross, dot, scale, sub, unit, V},
        Mesh,
    },
};
use base64::{engine::general_purpose::STANDARD, Engine};

pub(super) const VIEWS: [&str; 7] = ["front", "side", "top", "iso", "rear", "left", "bottom"];

#[derive(Clone, Copy, Default)]
pub(super) struct Frame {
    pub target: Option<V>,
    pub width: Option<f64>,
}

pub(super) struct Raster {
    pub visible: Vec<usize>,
    pub projected: Vec<usize>,
    pub margin: usize,
    pub clipped: bool,
    pub width: f64,
    pub center: V,
    pub pixels: Vec<usize>,
    pub size: usize,
}

const EMPTY: usize = usize::MAX;

pub(super) fn colour(index: usize) -> [u8; 3] {
    [
        (48 + index * 127 % 192) as u8,
        (48 + (index * 83 + index / 192) % 192) as u8,
        (48 + index * 149 % 192) as u8,
    ]
}

impl Raster {
    pub fn png(&self) -> Result<String> {
        let mut img = Image::new(self.size, self.size, [0; 4]);
        for (p, &id) in img.pixels.iter_mut().zip(&self.pixels) {
            if id != EMPTY {
                let [r, g, b] = colour(id);
                *p = [r, g, b, 255];
            }
        }
        let mut bytes = Vec::new();
        img.encode_png(&mut bytes, true)?;
        Ok(STANDARD.encode(bytes))
    }

    pub fn silhouette(&self) -> Vec<bool> {
        self.pixels.iter().map(|&p| p != EMPTY).collect()
    }
}

struct Camera {
    axes: [V; 3],
    center: V,
    size: usize,
    width: f64,
    clipped: bool,
}

fn axes(view: &str) -> Result<[V; 3]> {
    let (eye, up) = match view {
        "front" => ([0., 0., 1.], [0., 1., 0.]),
        "rear" => ([0., 0., -1.], [0., 1., 0.]),
        "top" => ([0., 1., 0.], [0., 0., -1.]),
        "bottom" => ([0., -1., 0.], [0., 0., 1.]),
        "side" => ([1., 0., 0.], [0., 1., 0.]),
        "left" => ([-1., 0., 0.], [0., 1., 0.]),
        "iso" => (unit([1.; 3]).unwrap(), [0., 1., 0.]),
        _ => return Err(format!("unknown camera {view:?}").into()),
    };
    let right = unit(cross(up, eye)).unwrap();
    Ok([right, cross(eye, right), eye])
}

impl Camera {
    fn new(meshes: &[&Mesh], view: &str, size: usize, margin: usize, frame: Frame) -> Result<Self> {
        let axes = axes(view)?;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for m in meshes {
            for &index in &m.indices {
                let point = m.positions[index as usize].map(f64::from);
                for k in 0..3 {
                    let x = dot(point, axes[k]);
                    lo[k] = lo[k].min(x);
                    hi[k] = hi[k].max(x);
                }
            }
        }
        let mid = scale(add(lo, hi), 0.5);
        let center = frame.target.unwrap_or_else(|| {
            add(
                add(scale(axes[0], mid[0]), scale(axes[1], mid[1])),
                scale(axes[2], mid[2]),
            )
        });
        let fill = 0.88_f64.min((size - 2 * margin) as f64 / size as f64);
        let width = frame
            .width
            .unwrap_or_else(|| (hi[0] - lo[0]).max(hi[1] - lo[1]) / fill);
        if width <= 0. || !width.is_finite() {
            return Err(format!("scene has no extent in {view}").into());
        }
        let clipped = (0..2).any(|k| {
            let c = dot(center, axes[k]);
            lo[k] < c - width * 0.5 || hi[k] > c + width * 0.5
        });
        Ok(Self {
            axes,
            center,
            size,
            width,
            clipped,
        })
    }

    fn project(&self, p: [f32; 3]) -> V {
        let point = sub(p.map(f64::from), self.center);
        let mid = self.size as f64 / 2.;
        let k = self.size as f64 / self.width;
        [
            mid + k * dot(point, self.axes[0]),
            mid - k * dot(point, self.axes[1]),
            dot(point, self.axes[2]),
        ]
    }
}

fn charge(budget: &mut usize, work: usize) -> Result<()> {
    if work > *budget {
        *budget = 0;
        return Err(super::Fault {
            code: "inspection_budget".into(),
            message:
                "Inspection work limit exceeded. Reduce resolution, views, part count or trials."
                    .into(),
            report: None,
        });
    }
    *budget -= work;
    Ok(())
}

struct Depth {
    nearest: Vec<f64>,
    owner: Vec<usize>,
    last: Vec<usize>,
    size: usize,
}

impl Depth {
    fn draw(&mut self, [a, b, c]: [V; 3], id: usize, budget: &mut usize) -> Result<usize> {
        let u = sub(b, a);
        let v = sub(c, a);
        let denominator = u[0] * v[1] - v[0] * u[1];
        if denominator.abs() < 1e-12 {
            return Ok(0);
        }
        let span = |k: usize| {
            let lo = a[k].min(b[k]).min(c[k]).floor() as usize;
            let hi = a[k].max(b[k]).max(c[k]).ceil() as usize;
            lo.min(self.size)..hi.min(self.size)
        };
        let (xs, ys) = (span(0), span(1));
        charge(budget, xs.len() * ys.len())?;
        let mut count = 0;
        for y in ys {
            for x in xs.clone() {
                let dx = x as f64 + 0.5 - a[0];
                let dy = y as f64 + 0.5 - a[1];
                let s = (dx * v[1] - dy * v[0]) / denominator;
                let t = (dy * u[0] - dx * u[1]) / denominator;
                if s < -1e-10 || t < -1e-10 || s + t > 1. + 1e-10 {
                    continue;
                }
                let i = y * self.size + x;
                if self.last[i] != id {
                    self.last[i] = id;
                    count += 1;
                }
                let z = a[2] + s * u[2] + t * v[2];
                if z > self.nearest[i] {
                    self.owner[i] = id;
                    self.nearest[i] = z;
                }
            }
        }
        Ok(count)
    }
}

pub(super) fn draw(
    meshes: &[&Mesh],
    view: &str,
    size: usize,
    margin: usize,
    frame: Frame,
    budget: &mut usize,
) -> Result<Raster> {
    // Even a completely clipped view must allocate and scan the pixel buffer.
    charge(budget, size * size)?;
    for mesh in meshes {
        charge(budget, mesh.indices.len() + mesh.positions.len())?;
    }
    let camera = Camera::new(meshes, view, size, margin, frame)?;
    let mut depth = Depth {
        nearest: vec![f64::NEG_INFINITY; size * size],
        owner: vec![EMPTY; size * size],
        last: vec![EMPTY; size * size],
        size,
    };
    let mut projected = vec![0; meshes.len()];
    for (id, m) in meshes.iter().enumerate() {
        let points = m
            .positions
            .iter()
            .map(|&p| camera.project(p))
            .collect::<Vec<_>>();
        for face in m.indices.as_chunks::<3>().0 {
            projected[id] += depth.draw(face.map(|i| points[i as usize]), id, budget)?;
        }
    }
    let mut visible = vec![0; meshes.len()];
    let mut margin = size;
    for (i, &id) in depth.owner.iter().enumerate() {
        if id != EMPTY {
            visible[id] += 1;
            let (x, y) = (i % size, i / size);
            margin = margin.min(x).min(y).min(size - 1 - x).min(size - 1 - y);
        }
    }
    Ok(Raster {
        visible,
        projected,
        margin,
        clipped: camera.clipped,
        width: camera.width,
        center: camera.center,
        pixels: depth.owner,
        size,
    })
}
