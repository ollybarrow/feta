//! Transfer a measured planar pattern into a named part's native sketch.
mod schema;

use super::{super::optional, arg, candidate, normal, plate, Edit, Point, Result, Session};
use crate::{
    glb,
    inspect::import,
    model::{Contour, Mesh, ProfileExtrusion},
    operations::{
        spatial, surface_error,
        vision::template::{self, Opening},
    },
};
pub(in super::super) use schema::descriptor;
use serde_json::{json, Value};
use std::collections::HashSet;

fn contour(f: &Opening, mid: Point) -> Contour {
    let center = [mid[0] + f.center[0] / 1000., mid[1] + f.center[1] / 1000.];
    if f.round {
        Contour::Circle {
            center,
            radius: f.size[0] / 2000.,
        }
    } else {
        Contour::Rectangle {
            center,
            size: f.size.map(|x| x / 1000.),
            radius: 0.,
        }
    }
}

// Upper bound in mm on the distance between corresponding boundary points.
// A small centroid change alone could disguise a large diameter error.
fn change(a: &Contour, b: &Contour) -> Option<f64> {
    match (a, b) {
        (
            Contour::Circle {
                center: x,
                radius: r,
            },
            Contour::Circle {
                center: y,
                radius: s,
            },
        ) => Some(((x[0] - y[0]).hypot(x[1] - y[1]) + (r - s).abs()) * 1000.),
        (
            Contour::Rectangle {
                center: x,
                size: w,
                radius: 0.,
            },
            Contour::Rectangle {
                center: y,
                size: h,
                radius: 0.,
            },
        ) => {
            let d = |i: usize| (x[i] - y[i]).abs() + 0.5 * (w[i] - h[i]).abs();
            Some(d(0).hypot(d(1)) * 1000.)
        }
        _ => None,
    }
}

fn apply(
    spec: &mut ProfileExtrusion,
    args: &Value,
    tolerance: f64,
) -> Result<(Value, Vec<[f64; 3]>)> {
    let max_change: f64 = optional(args, "maxChangeMm", 0.)?;
    if !(0.0..=100.).contains(&max_change) {
        return Err("maxChangeMm must be between 0 and 100".into());
    }
    let Contour::Rectangle { center, size, .. } = spec.profile else {
        return Err("fit the reference to rectangular stock".into());
    };
    let (mut report, features) = template::read(args, size.map(|s| s * 1000.), tolerance)?;
    let [u, v, k] = spec.plane.axes();
    let mut samples = Vec::new();
    let mut actions = Vec::new();
    let mut used = HashSet::new();
    let mut holes = spec.holes.clone();
    for f in features {
        let cut = contour(&f, center);
        // Compare to the original holes, never to another fitted aperture.
        let mut matches = spec.holes.iter().enumerate().filter_map(|(i, h)| {
            change(h, &cut)
                .filter(|&d| d <= max_change.max(tolerance))
                .map(|d| (i, d))
        });
        let (index, action) = match matches.next() {
            Some((i, _)) if matches.next().is_some() || !used.insert(i) => {
                return Err("ambiguous aperture match, reduce maxChangeMm or toleranceMm".into())
            }
            Some((i, d)) if d <= tolerance => (i, "preserved"),
            Some((i, _)) => {
                holes[i] = cut;
                (i, "revised")
            }
            None if max_change > 0. => return Err("no corresponding cut within maxChangeMm".into()),
            None => {
                holes.push(cut);
                (holes.len() - 1, "added")
            }
        };
        actions.push(
            json!({"index":index,"action":action,"type":if f.round{"circle"}else{"rectangle"},
            "centerMm":f.center,"sizeMm":f.size}),
        );
        for [x, y] in f.samples {
            let mut p = spec.origin;
            p[u] += center[0] + x / 1000.;
            p[v] += center[1] + y / 1000.;
            p[k] += spec.distance / 2.;
            samples.push(p);
        }
    }
    spec.holes = holes;
    for tag in ["added", "revised", "preserved"] {
        report[tag] = json!(actions.iter().filter(|f| f["action"] == tag).count());
    }
    report["features"] = Value::Array(actions);
    Ok((report, samples))
}

fn verify(mesh: &Mesh, k: usize, samples: &[[f64; 3]], tol: f64) -> Result<Value> {
    let stats = spatial::inspect(mesh);
    if stats["watertight"] != true
        || stats["topology"]["components"] != 1
        || stats["volumeM3"].as_f64().is_none_or(|v| v <= 0.)
    {
        return Err("pattern must leave one closed, oriented solid".into());
    }
    // A cap can be closer than the cut wall on thin sheet. Only triangles
    // spanning the extrusion thickness can witness a perimeter measurement.
    let depth = |i: u32| mesh.positions[i as usize][k];
    let walls = Mesh {
        positions: mesh.positions.clone(),
        indices: mesh
            .indices
            .chunks_exact(3)
            .filter(|tri| depth(tri[0]) != depth(tri[1]) || depth(tri[0]) != depth(tri[2]))
            .flatten()
            .copied()
            .collect(),
        ..Mesh::default()
    };
    let check = surface_error::measure(&walls, samples, tol / 1000.)?;
    if check["pass"] != true {
        return Err(
            "exported walls miss the corrected template, check tolerance and resolution".into(),
        );
    }
    Ok(check["maxErrorMm"].clone())
}

pub(in super::super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if args.get("parts").is_none() || edit.selected.len() != 1 {
        return Err("select a single rectangular panel".into());
    }
    let tolerance: f64 = arg(args, "toleranceMm")?;
    if !(0.01..=2.).contains(&tolerance) {
        return Err("toleranceMm must be between 0.01 and 2".into());
    }
    let target = edit.selected[0];
    let stock = &mut edit.scene.parts[target].shape;
    let k = normal(stock)?;
    let (mut report, samples) = apply(plate(stock, k)?, args, tolerance)?;
    let (wire, session) = candidate(edit.scene)?;
    let native = session.meshes()[target];
    report["nativeMaxMm"] = verify(native, k, &samples, tolerance)?;
    let exported = import::glb(&glb::packed(&[native])?)?;
    report["packedMaxMm"] = verify(&exported.meshes[0], k, &samples, tolerance)?;
    Ok((
        json!({"scene":wire,"bakedParts":[],"template":report}),
        session,
    ))
}
