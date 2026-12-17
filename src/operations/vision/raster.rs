//! Count one projected hit per mesh and resolve occlusion using nearest depth.
//! Diagnostics revisit the same samples to identify the foreground blockers.
mod camera;
mod diagnostics;
#[cfg(test)]
mod tests;
mod triangles;

pub(super) use diagnostics::diagnose;

use super::Result;
use crate::{
    inspect::image::Image,
    model::{math::V, Mesh},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use camera::Camera;
use triangles::samples;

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

pub(super) const EMPTY: usize = usize::MAX;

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

pub(super) struct Diagnostics {
    pub raster: Raster,
    pub shaded: Vec<[u8; 4]>,
    pub projected_bounds: Vec<Option<[usize; 4]>>,
    pub clipped: Vec<bool>,
    pub blockers: Vec<Vec<(usize, usize)>>,
    camera: Camera,
    depths: Vec<f64>,
}

pub(super) fn draw(
    meshes: &[&Mesh],
    view: &str,
    size: usize,
    margin: usize,
    frame: Frame,
    budget: &mut usize,
) -> Result<Raster> {
    Ok(trace(meshes, view, size, margin, frame, budget)?.0)
}

fn trace(
    meshes: &[&Mesh],
    view: &str,
    size: usize,
    margin: usize,
    frame: Frame,
    budget: &mut usize,
) -> Result<(Raster, Camera, Vec<f64>)> {
    // Even a completely clipped view must allocate and scan the pixel buffer.
    charge(budget, size * size)?;
    for mesh in meshes {
        charge(budget, mesh.indices.len() + mesh.positions.len())?;
    }
    let camera = Camera::new(meshes, view, size, margin, frame)?;
    let mut nearest = vec![f64::NEG_INFINITY; size * size];
    let mut owner = vec![EMPTY; size * size];
    let mut last = vec![EMPTY; size * size];
    let mut projected = vec![0; meshes.len()];
    for (id, mesh) in meshes.iter().enumerate() {
        samples(mesh, &camera, size, budget, |_, hit| {
            let i = hit.pixel;
            if last[i] != id {
                last[i] = id;
                projected[id] += 1;
            }
            if hit.depth > nearest[i] {
                owner[i] = id;
                nearest[i] = hit.depth;
            }
        })?;
    }
    let mut visible = vec![0; meshes.len()];
    let mut margin = size;
    for (i, &id) in owner.iter().enumerate() {
        if id != EMPTY {
            visible[id] += 1;
            let (x, y) = (i % size, i / size);
            margin = margin.min(x).min(y).min(size - 1 - x).min(size - 1 - y);
        }
    }
    let raster = Raster {
        visible,
        projected,
        margin,
        clipped: camera.clipped,
        width: camera.width,
        center: camera.center,
        pixels: owner,
        size,
    };
    Ok((raster, camera, nearest))
}
