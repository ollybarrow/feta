//! Certify the whole aperture, not just its end points. Distances to
//! the centre segment bound every point of the round-ended slot.
use super::{super::super::projection::travel_radius, strips::edges, Fit, Point, Result};
use crate::{
    collision::segment_gap2,
    model::{caps::turn, math::V, Contour, Mesh, ProfileExtrusion},
};

pub(super) struct Measurements {
    pub area: f64,
    pub web: f64,
    pub radius: f64,
}

fn stock_area(rings: &[Vec<Point>]) -> f64 {
    // Material is on the left for every oriented contour.
    rings
        .iter()
        .map(|r| edges(r).map(|(a, b)| turn(r[0], a, b) * 0.5).sum::<f64>())
        .sum()
}

fn cap_area(panel: &Mesh, [u, v, k]: [usize; 3]) -> Result<f64> {
    let mut area = 0.;
    for tri in panel.indices.as_chunks::<3>().0 {
        let points = tri.map(|i| panel.positions[i as usize].map(f64::from));
        let [a, b, c] = points.map(|p| [p[u], p[v]]);
        let twice = turn(a, b, c).abs();
        if twice != 0. && (points[0][k] != points[1][k] || points[1][k] != points[2][k]) {
            return Err("non-prismatic face in vented panel".into());
        }
        area += twice * 0.25; // two parallel caps
    }
    Ok(area)
}

pub(super) fn measure(
    stock: &ProfileExtrusion,
    rings: &[Vec<Point>],
    cuts: &[Contour],
    panel: &Mesh,
    obstacles: &[&Mesh],
    fit: &Fit,
) -> Result<Measurements> {
    let axes = stock.plane.axes();
    let [u, v, _] = axes;
    let mut web = f64::INFINITY;
    let mut radius = f64::INFINITY;
    let mut segments = Vec::new();
    let flat = |[x, y]: Point| [x, y, 0.];
    let project = |p: V| [p[u], p[v], 0.];
    let all = [f64::NEG_INFINITY, f64::INFINITY];
    let r = fit.width / 2.;
    for cut in cuts {
        let Contour::Slot {
            center,
            length,
            angle_deg,
            ..
        } = cut
        else {
            return Err("expected a vent slot".into());
        };
        let dir = if *angle_deg == 0. { u } else { v };
        let [a, b] = [-1., 1.].map(|sign| {
            let mut p = stock.origin;
            p[u] += center[0];
            p[v] += center[1];
            p[dir] += sign * (length - fit.width) / 2.;
            p
        });
        radius = radius.min(travel_radius(panel, a, b, axes, all));
        for obstacle in obstacles {
            web = web.min(travel_radius(obstacle, a, b, axes, all) - r);
        }
        let (a, b) = (project(a), project(b));
        for &(c, d) in &segments {
            web = web.min(segment_gap2(a, b, c, d).sqrt() - fit.width);
        }
        for ring in rings {
            for (c, d) in edges(ring) {
                web = web.min(segment_gap2(a, b, flat(c), flat(d)).sqrt() - r);
            }
        }
        segments.push((a, b));
    }
    let area = stock_area(rings) - cap_area(panel, axes)?;
    // Budget one chord/position tolerance per side of a web.
    let web = web - 2. * stock.tolerance;
    if area < fit.target || web < fit.web || radius < r - stock.tolerance {
        return Err(format!(
            "vent verification failed: {:.4} mm² open, {:.5} mm web, {:.5} mm open radius",
            area * 1e6,
            web * 1000.,
            radius * 1000.
        )
        .into());
    }
    Ok(Measurements { area, web, radius })
}
