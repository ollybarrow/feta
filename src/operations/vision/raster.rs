//! Project each triangle once. At each pixel we count one projected hit per
//! mesh before resolving occlusion using the nearest depth of all meshes.
mod camera;

use super::Result;
use crate::{
    inspect::image::Image,
    model::{
        math::{sub, V},
        Mesh,
    },
};
use base64::{engine::general_purpose::STANDARD, Engine};
use camera::Camera;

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
