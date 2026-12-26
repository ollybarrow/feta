//! Dimension the shared cut and cover directly from the internal assembly.
use super::{arg, Bounds, Point, Result, V};
use crate::{
    collision::segment_gap2,
    model::{Contour, Part, ProfileExtrusion, Shape},
};
use serde_json::Value;

pub(super) struct Design {
    pub axes: [usize; 3],
    pub axis: V,
    pub gap: f64,
    pub opening: Point,
    pub cover: Point,
    pub lift: f64,
    pub withdrawal: f64,
}

// The whole rectangular flange must sit on stock. A valid central opening
// proves the centre lies in material. Reject any outline or existing cut
// touching the rectangle, including small holes completely enclosed by it.
fn support(plate: &ProfileExtrusion, center: Point, size: Point) -> Result<()> {
    let limits = |sign: f64| [0, 1].map(|i| center[i] + sign * size[i] / 2.);
    let ([x, y], [r, t]) = (limits(-1.), limits(1.));
    let corners = [[x, y, 0.], [r, y, 0.], [r, t, 0.], [x, t, 0.]];
    for ring in plate.rings()? {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let flat = |p: Point| [p[0], p[1], 0.];
            if ((x..=r).contains(&a[0]) && (y..=t).contains(&a[1]))
                || (0..4).any(|i| {
                    segment_gap2(flat(*a), flat(*b), corners[i], corners[(i + 1) % 4])
                        <= plate.tolerance.powi(2)
                })
            {
                return Err("cover flange crosses an existing cut or panel edge".into());
            }
        }
    }
    Ok(())
}

pub(super) fn cut(
    panel: &mut ProfileExtrusion,
    group: Bounds,
    name: &str,
    args: &Value,
) -> Result<(Design, Part)> {
    let mm = |key, range: std::ops::RangeInclusive<f64>| -> Result<f64> {
        let n: f64 = arg(args, key)?;
        if !range.contains(&n) {
            return Err(format!("{key} outside {range:?} mm").into());
        }
        Ok(n / 1000.)
    };
    let gap = mm("clearanceMm", 0.1..=10.)?;
    let flange = mm("flangeMm", 8.0..=100.)?;
    let thick = mm("thicknessMm", 0.5..=50.)?;
    let axes = panel.plane.axes();
    let [u, v, k] = axes;
    let start = panel.origin[k];
    let end = start + panel.distance;
    let (lo, hi) = (start.min(end), start.max(end));
    let (face, sign, depth) = if group.low[k] > hi {
        (lo, -1., group.high[k] - lo)
    } else if group.high[k] < lo {
        (hi, 1., hi - group.low[k])
    } else {
        return Err("all service parts must be recessed behind the same panel face".into());
    };
    let mut axis = [0.; 3];
    axis[k] = sign;
    let middle = [u, v].map(|i| (group.low[i] + group.high[i]) / 2.);
    let center = [middle[0] - panel.origin[u], middle[1] - panel.origin[v]];
    // Allow 20 microns for tessellation. Check the actual exported gap.
    let opening = [u, v].map(|i| group.high[i] - group.low[i] + 2. * (gap + 0.00002));
    let cover = opening.map(|n| n + 2. * flange);
    support(panel, middle, cover)?;
    panel.holes.push(Contour::Rectangle {
        center,
        size: opening,
        radius: gap,
    });
    let mut origin = [0.; 3];
    origin[u] = middle[0];
    origin[v] = middle[1];
    origin[k] = face;
    let mut lid = ProfileExtrusion {
        plane: panel.plane,
        origin,
        distance: sign * thick,
        tolerance: 0.00001,
        profile: Contour::Rectangle {
            center: [0.; 2],
            size: cover,
            radius: gap + flange / 2.,
        },
        holes: Vec::new(),
    };
    for signs in [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]] {
        let hole = |base: Point| Contour::Circle {
            center: [0, 1].map(|i| base[i] + signs[i] * (opening[i] + flange) / 2.),
            radius: 0.0018,
        };
        lid.holes.push(hole([0.; 2]));
        panel.holes.push(hole(center));
    }
    let lift = depth + 0.01;
    let withdrawal = lift + 0.02;
    let design = Design {
        axes,
        axis,
        gap,
        opening,
        cover,
        lift,
        withdrawal,
    };
    let part = Part {
        name: name.into(),
        shape: Shape::ProfileExtrusion(lid),
        color: Some("#42887F".into()),
        material: None,
    };
    Ok((design, part))
}
