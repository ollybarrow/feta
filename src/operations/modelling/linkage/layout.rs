use super::super::{pins::pin, positive};
use super::{arg, Cycle, Part, Result, Value};
use crate::model::{math::V, Contour, Plane, ProfileExtrusion, Shape};

pub(in super::super) struct Layout {
    pub shapes: [Shape; 5],
    pub report: Value,
    pub clearance: f64,
    pub layer: f64,
    pub bridge: f64,
    pub stud_center: [f64; 2],
    pub stud_bore: f64,
}

fn circle(center: [f64; 2], radius: f64) -> Contour {
    Contour::Circle { center, radius }
}

pub(in super::super) fn design(
    pins: [&Part; 2],
    names: &[String; 5],
    args: &Value,
    drive_span: Option<[f64; 2]>,
) -> Result<Layout> {
    let a = pin(pins[0])?;
    let b = pin(pins[1])?;
    if a.plane != b.plane {
        return Err("linkage pins must have parallel axes".into());
    }
    let [u, v, k] = a.plane.axes();
    let (dx, dy) = (b.center[u] - a.center[u], b.center[v] - a.center[v]);
    let mm = |key| positive(arg::<f64>(args, key)? / 1000.);
    let cycle = Cycle::fit(
        dx.hypot(dy),
        mm("rockerMm")?,
        mm("couplerMm")?,
        arg(args, "swingDeg")?,
    )?;
    let width = mm("widthMm")?;
    let thickness = mm("thicknessMm")?;
    let stud = mm("studRadiusMm")?;
    let clearance = mm("boreClearanceMm")?;
    let gap = mm("axialGapMm")?;
    if !(0.00001..=0.005).contains(&clearance) || gap < 0.0001 {
        return Err("require boreClearanceMm 0.01 to 5 and axialGapMm at least 0.1".into());
    }
    // A geared crank shares its layer with the input wheel. The coupler
    // must pass above the highest pin, even on unequal shafts.
    let drive = drive_span.unwrap_or(a.span);
    let lo = a.span[0].max(b.span[0]).max(drive[0]);
    let hi = a.span[1].min(b.span[1]).min(drive[1]);
    if thickness > hi - lo + 1e-12 {
        return Err("thicknessMm must fit within the shared pin span".into());
    }
    // Budget 10 microns for chord and packing error, 0.1 mm of material
    // between bores and on the outside edge. Keep swept arms disjoint.
    let bore = |r: f64| r + clearance + 0.00001;
    let web = 0.0001;
    if width / 2. < bore(a.radius.max(b.radius).max(stud)) + web
        || cycle.crank < bore(a.radius) + bore(stud) + web
        || cycle.rocker < bore(b.radius) + bore(stud) + web
        || cycle.rod < 2. * bore(stud) + web
    {
        return Err("insufficient material around linkage bores".into());
    }
    if cycle.ground < cycle.crank + cycle.rocker + width + web {
        return Err("crank and rocker swept envelopes overlap".into());
    }

    let bottom = (lo + hi - thickness) / 2.;
    let bridge = a.span[1].max(b.span[1]).max(drive[1]) + gap;
    let normal = if a.plane == Plane::Xz { -1. } else { 1. };
    let mut axis = [0.; 3];
    axis[k] = normal;
    let [_, alpha, _] = cycle.angles(0.);
    let bearing = dy.atan2(dx);
    let offset = |p: V, r: f64, t: f64| [p[u] + r * t.cos(), p[v] + r * t.sin()];
    let fixed = [[a.center[u], a.center[v]], [b.center[u], b.center[v]]];
    let x = offset(a.center, cycle.crank, bearing);
    let y = offset(b.center, cycle.rocker, bearing + alpha);
    let pivots = [fixed[0], fixed[1], x, y].map(|[px, py]| {
        let mut point = [0.; 3];
        point[u] = px;
        point[v] = py;
        point[k] = (lo + hi) / 2.;
        point
    });
    let report = cycle.report(names, axis, pivots, clearance)?;

    let solid = |z, distance, profile, holes| {
        let mut origin = [0.; 3];
        origin[k] = z;
        Shape::ProfileExtrusion(ProfileExtrusion {
            plane: a.plane,
            origin,
            distance,
            tolerance: 0.000005,
            profile,
            holes,
        })
    };
    let bar = |p: [f64; 2], q: [f64; 2], radius, z| {
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let profile = Contour::Slot {
            center: [p[0] + dx / 2., p[1] + dy / 2.],
            length: dx.hypot(dy) + width,
            width,
            angle_deg: dy.atan2(dx).to_degrees(),
        };
        solid(
            z,
            thickness,
            profile,
            vec![circle(p, bore(radius)), circle(q, bore(stud))],
        )
    };
    let post = |center| {
        solid(
            bottom,
            bridge + thickness - bottom,
            circle(center, stud),
            vec![],
        )
    };
    let shapes = [
        bar(fixed[0], x, a.radius, bottom),
        bar(fixed[1], y, b.radius, bottom),
        bar(x, y, stud, bridge),
        post(x),
        post(y),
    ];
    Ok(Layout {
        shapes,
        report,
        clearance,
        layer: (lo + hi) / 2.,
        bridge,
        stud_center: x,
        stud_bore: bore(stud),
    })
}
