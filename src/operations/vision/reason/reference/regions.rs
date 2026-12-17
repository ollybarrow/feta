use super::super::parts::ranked;
use super::{Mesh, Raster, EMPTY};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_REGIONS: usize = 16;
const MAX_PARTS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Difference {
    Missing,
    Extra,
    Appearance,
}

// Mark each pixel when it enters the queue. Reuse its storage even for a
// checkerboard of thousands of one-pixel components.
fn flood(
    pixels: &mut Vec<usize>,
    errors: &mut [Option<Difference>],
    size: usize,
    start: usize,
    kind: Difference,
) {
    pixels.clear();
    pixels.push(start);
    let mut head = 0;
    while head < pixels.len() {
        let i = pixels[head];
        head += 1;
        let mut visit = |p: usize| {
            if errors[p] == Some(kind) {
                errors[p] = None;
                pixels.push(p);
            }
        };
        if i % size > 0 {
            visit(i - 1);
        }
        if i % size < size - 1 {
            visit(i + 1);
        }
        if i >= size {
            visit(i - size);
        }
        if i / size < size - 1 {
            visit(i + size);
        }
    }
}

fn describe(kind: Difference, pixels: &[usize], meshes: &[&Mesh], raster: &Raster) -> Value {
    let size = raster.size;
    let (mut left, mut top, mut right, mut bottom) = (size, size, 0, 0);
    let mut owners = BTreeMap::new();
    for &i in pixels {
        let (x, y) = (i % size, i / size);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + 1);
        bottom = bottom.max(y + 1);
        let id = raster.pixels[i];
        if id != EMPTY {
            *owners.entry(id).or_insert(0usize) += 1;
        }
    }
    let part_count = owners.len();
    let parts = ranked(meshes, owners.into_iter(), MAX_PARTS);
    let (label, guidance) = match kind {
        Difference::Missing => (
            "missing",
            "Check framing and the expected outline or openings. No part covers these pixels.",
        ),
        Difference::Extra => (
            "extra",
            "Check the listed parts for excess extent, misplaced features or blocked openings.",
        ),
        Difference::Appearance => (
            "appearance",
            "Compare lighting and the listed parts' material colours under the same view.",
        ),
    };
    json!({
        "kind":label, "bounds":[left,top,right-left,bottom-top], "pixels":pixels.len(),
        "partCount":part_count, "parts":parts, "guidance":guidance
    })
}

pub(super) fn largest(
    errors: &mut [Option<Difference>],
    meshes: &[&Mesh],
    raster: &Raster,
    min: usize,
) -> (usize, Vec<Value>) {
    let mut count = 0;
    let mut pixels = Vec::new();
    let mut best = Vec::new();
    for i in 0..errors.len() {
        let Some(kind) = errors[i].take() else {
            continue;
        };
        flood(&mut pixels, errors, raster.size, i, kind);
        if pixels.len() < min {
            continue;
        }
        count += 1;
        // Break equal-area ties by the first pixel in row-major order.
        let pos = best.partition_point(|&(area, _)| area >= pixels.len());
        if pos < MAX_REGIONS {
            let region = describe(kind, &pixels, meshes, raster);
            best.insert(pos, (pixels.len(), region));
            best.truncate(MAX_REGIONS);
        }
    }
    (count, best.into_iter().map(|(_, region)| region).collect())
}
