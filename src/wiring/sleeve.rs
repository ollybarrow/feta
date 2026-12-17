//! A sleeve follows the wire loft's exact ring frames. Matching its facets
//! and diagonals keeps the two skins flush even on compound bends.
use crate::model::{
    self, loft,
    math::{add, cross, dot, scale, sub, V},
    Indexed, Part, Ring, Shape, Surface,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::TAU;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sleeve {
    pub wall_mm: f64,
    pub color: Option<String>,
}

// Use the same number of sides as the insulated wire.
const SIDES: usize = 16;

fn connect(indices: &mut Vec<u32>, first: usize, next: usize, reverse: bool) {
    for j in 0..SIDES {
        let k = (j + 1) % SIDES;
        let [a, b, c, d] = [first + j, first + k, next + k, next + j].map(|i| i as u32);
        if reverse {
            indices.extend([a, c, b, a, d, c]);
        } else {
            indices.extend([a, b, c, a, c, d]);
        }
    }
}

pub(super) fn build(
    name: &str,
    sleeve: &Sleeve,
    diameter: f64,
    points: &[V],
) -> Result<(Part, Value), String> {
    let color = sleeve.color.as_deref().unwrap_or("#344359");
    model::parse_color(Some(color))?;
    if !(0.01..=10.).contains(&sleeve.wall_mm) {
        return Err("sleeve wall_mm must be 0.01 to 10".into());
    }
    let outer = diameter + 2. * sleeve.wall_mm;
    let rings: Vec<_> = points
        .iter()
        .map(|point| Ring {
            center: point.map(|x| x / 1000.),
            radius: [diameter / 2000.; 2],
            twist: 0.,
        })
        .collect();
    let tangents = loft::tangents(&rings)?;
    let mut u = loft::initial_width(tangents[0]);
    let circle: [_; SIDES] = std::array::from_fn(|i| (TAU * i as f64 / SIDES as f64).sin_cos());
    let stride = 2 * SIDES;
    let mut positions = Vec::with_capacity(stride * (rings.len() + 2));
    let mut indices = Vec::with_capacity(6 * stride * rings.len());
    for (i, (ring, &t)) in rings.iter().zip(&tangents).enumerate() {
        if i > 0 {
            u = loft::transport(u, tangents[i - 1], t).ok_or("sleeve frame reverses")?;
        }
        let v = cross(t, u);
        for radius in [outer / 2000., ring.radius[0]] {
            let (width, height) = (scale(u, radius), scale(v, radius));
            for (s, c) in circle {
                positions.push(add(ring.center, add(scale(width, c), scale(height, s))));
            }
        }
        if i > 0 {
            let curr = stride * i;
            connect(&mut indices, curr - stride, curr, false);
            connect(&mut indices, curr - SIDES, curr + SIDES, true);
        }
    }
    // Duplicate the two rims for crisp shading, as on the wire's end caps.
    // Bridge only the annulus, leaving the full bore open at each end.
    for (start, reverse) in [(0, true), (stride * (rings.len() - 1), false)] {
        let rim = positions.len();
        positions.extend_from_within(start..start + stride);
        connect(&mut indices, rim, rim + SIDES, reverse);
    }
    let part = Part {
        name: format!("{name}.sleeve"),
        color: Some(color.into()),
        material: Some(Surface {
            roughness: Some(0.74),
            ..Default::default()
        }),
        shape: Shape::Mesh(Indexed {
            positions,
            indices,
            normals: None,
            texcoords: None,
            colors: None,
        }),
    };
    let length: f64 = points
        .windows(2)
        .map(|p| {
            let d = sub(p[1], p[0]);
            dot(d, d).sqrt()
        })
        .sum();
    let report = json!({
        "name": part.name,
        "color": color,
        "length_mm": length,
        "wall_mm": sleeve.wall_mm,
        "diameter_mm": outer
    });
    Ok((part, report))
}

#[cfg(test)]
mod tests;
