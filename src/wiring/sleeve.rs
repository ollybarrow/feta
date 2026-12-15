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
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn example() -> Sleeve {
        serde_json::from_value(json!({"wall_mm":0.5})).unwrap()
    }

    // Weld the hard rims by position, then require exactly two oppositely
    // oriented faces per edge. This also detects duplicate triangles.
    fn assert_closed(mesh: &model::Mesh) {
        let mut edges = HashSet::new();
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|i| mesh.positions[i as usize].map(f32::to_bits));
            for edge in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(edge));
            }
        }
        for &(a, b) in &edges {
            assert!(edges.contains(&(b, a)));
        }
    }

    #[test]
    fn straight_sleeve_has_an_open_bore_correct_volume_and_winding() {
        let (part, report) = build("W1", &example(), 2., &[[0.; 3], [0., 0., 70.]]).unwrap();
        assert_eq!(
            report,
            json!({"name":"W1.sleeve","length_mm":70.0,"diameter_mm":3.0,
            "wall_mm":0.5,"color":"#344359"})
        );
        let mesh = model::generate(&part).unwrap();
        assert_closed(&mesh);
        assert!(mesh.positions.iter().all(|p| p[0].hypot(p[1]) > 0.00099));
        let mut volume = 0.;
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] =
                triangle.map(|i| mesh.positions[i as usize].map(|x| f64::from(x) * 1000.));
            volume += dot(a, cross(b, c)) / 6.;
        }
        let area = SIDES as f64 * (TAU / SIDES as f64).sin() * 0.5 * (1.5 * 1.5 - 1.);
        assert!((volume - area * 70.).abs() < 0.0001);
    }

    #[test]
    fn compound_bends_share_the_wire_facets_with_opposite_winding() {
        let points = [
            [0.; 3],
            [12., 0., 0.],
            [20., 4., 0.],
            [23., 12., 1.],
            [23., 20., 6.],
            [23., 20., 16.],
        ];
        let sleeve: Sleeve =
            serde_json::from_value(json!({"wall_mm":0.25,"color":"#123ABC"})).unwrap();
        let (mut part, report) = build("W2", &sleeve, 1.4, &points).unwrap();
        assert_eq!(report["color"], "#123ABC");
        let mesh = model::generate(&part).unwrap();
        assert_closed(&mesh);
        part.shape = Shape::Loft {
            rings: points
                .into_iter()
                .map(|p| Ring {
                    center: p.map(|v| v / 1000.),
                    radius: [1.4 / 2000.; 2],
                    twist: 0.,
                })
                .collect(),
            segments: Some(16),
        };
        let wire = model::generate(&part).unwrap();
        for i in 0..points.len() - 1 {
            for j in 0..2 * SIDES {
                let tri = i * 2 * SIDES + j;
                let inner = (2 * i + 1) * 2 * SIDES + j;
                let [a, b, c] =
                    wire.indices.as_chunks::<3>().0[tri].map(|k| wire.positions[k as usize]);
                assert_eq!(
                    mesh.indices.as_chunks::<3>().0[inner].map(|k| mesh.positions[k as usize]),
                    [a, c, b]
                );
            }
        }
    }

    #[test]
    fn rejects_invalid_walls_colours_and_routes() {
        assert!(serde_json::from_value::<Sleeve>(json!({"wall_mm":0.1,"width":1})).is_err());
        for wall in [0., 10.01] {
            let mut sleeve = example();
            let line = [[0.; 3], [5., 0., 0.]];
            sleeve.wall_mm = wall;
            assert!(build("W", &sleeve, 1., &line).is_err());
            sleeve.wall_mm = 0.1;
            sleeve.color = Some("blue".into());
            assert!(build("W", &sleeve, 1., &line).is_err());
        }
        assert!(build("W", &example(), 1., &[[0.; 3]; 2]).is_err());
        assert!(build("W", &example(), 1., &[]).is_err());
    }
}
