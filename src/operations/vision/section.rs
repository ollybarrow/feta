//! Trace one registered section. Preserve the image margins when mapping
//! pixel coordinates to space so drawings can have different extents.
use super::{mask::Source, Result};
use crate::model::math::{add, cross, dot, scale, unit, V};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::operations) enum Trace {
    Center,
    Upper,
    Lower,
}

pub(in crate::operations) struct Drawing {
    pub origin: V,
    pub right: V,
    pub down: V,
    columns: Vec<(usize, usize, usize)>,
}

impl Drawing {
    pub fn points(&self, trace: Trace) -> Vec<V> {
        self.columns
            .iter()
            .map(|&(x, first, after)| {
                let y = match trace {
                    Trace::Center => (first + after) as f64 / 2.,
                    Trace::Upper => first as f64,
                    Trace::Lower => after as f64,
                };
                add(
                    self.origin,
                    add(scale(self.right, x as f64 + 0.5), scale(self.down, y)),
                )
            })
            .collect()
    }
}

pub(in crate::operations) fn read(
    mut input: Value,
    remaining: usize,
    pixels: &mut usize,
) -> Result<Drawing> {
    if input.get("crop").is_some() {
        return Err("supply a complete section image with its calibrated origin".into());
    }
    let fields = input.as_object_mut().ok_or("expected a section drawing")?;
    let mut step = |key: &str| -> Result<V> {
        let value = fields.remove(key).ok_or_else(|| format!("missing {key}"))?;
        Ok(serde_json::from_value(value)?)
    };
    let origin = step("origin")?;
    let right = step("right")?;
    let down = step("down")?;
    let source = Source::deserialize(input)?;
    let r = unit(right).ok_or("invalid horizontal pixel step")?;
    let d = unit(down).ok_or("invalid vertical pixel step")?;
    let n = cross(r, d);
    if dot(n, n) < 1e-12 {
        return Err("right and down must be independent pixel steps".into());
    }
    let mask = source.decode()?;
    *pixels += mask.bits.len();
    if *pixels > 16_777_216 {
        return Err("section drawings exceed 16777216 pixels in total".into());
    }
    let [left, top, end, bottom] = mask.bounds;
    if mask.border || end - left < 2 {
        return Err("include a clear border and at least two columns of ink".into());
    }
    if end - left > remaining {
        return Err("at most 16384 traced columns and checkpoints in total".into());
    }
    let mut columns = Vec::with_capacity(end - left);
    let mut previous = None;
    for x in left..end {
        let marked = |y: usize| mask.bits[y * mask.width + x];
        let first = (top..bottom)
            .find(|&y| marked(y))
            .ok_or_else(|| format!("gap at column {x}"))?;
        let after = (first + 1..bottom).find(|&y| !marked(y)).unwrap_or(bottom);
        if (after..bottom).any(marked) {
            return Err(format!("multiple traces at column {x}").into());
        }
        // Runs are half open. Equal end and start coordinates touch
        // diagonally, consistent with the marker detector.
        if let Some((a, b)) = previous {
            if first > b || after < a {
                return Err(format!("disconnected trace at column {x}").into());
            }
        }
        previous = Some((first, after));
        columns.push((x, first, after));
    }
    Ok(Drawing {
        origin,
        right,
        down,
        columns,
    })
}
