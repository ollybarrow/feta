//! Change a native length from an identifiable, stationary end.
mod lathe;
mod verify;

use super::{arg, candidate, Edit, Result, Session, V};
use crate::model::{Plane, Shape};
use serde_json::{json, Value};

struct Change {
    direction: V,
    // World projection between the last fixed and first moving rings.
    cut: f64,
    kind: &'static str,
}

fn modify(shape: &mut Shape, args: &Value, delta: f64) -> Result<Change> {
    if args.get("fixedFace").is_some() && !matches!(shape, Shape::Box { .. }) {
        return Err("fixedFace applies to boxes only".into());
    }
    let mut direction = [0.; 3];
    match shape {
        Shape::Lathe(spec) => lathe::extend(spec, delta),
        Shape::ProfileExtrusion(spec) => {
            let k = match spec.plane {
                Plane::Xy => 2,
                Plane::Xz => 1,
                Plane::Yz => 0,
            };
            let depth = spec.distance.abs();
            if depth + delta <= 0. {
                return Err("change would consume the extrusion".into());
            }
            direction[k] = spec.distance.signum();
            spec.distance = direction[k] * (depth + delta);
            Ok(Change {
                direction,
                cut: direction[k] * spec.origin[k] + depth / 2.,
                kind: "extrusion",
            })
        }
        Shape::Box { center, size } => {
            let (k, sign) = match arg(args, "fixedFace")? {
                "-x" => (0, 1.),
                "+x" => (0, -1.),
                "-y" => (1, 1.),
                "+y" => (1, -1.),
                "-z" => (2, 1.),
                "+z" => (2, -1.),
                _ => return Err("expected a signed box face such as -y".into()),
            };
            if size[k] + delta <= 0. {
                return Err("change would consume the box".into());
            }
            direction[k] = sign;
            let cut = sign * center[k];
            size[k] += delta;
            center[k] += sign * delta / 2.;
            Ok(Change {
                direction,
                cut,
                kind: "box",
            })
        }
        _ => Err("expected a headed lathe, profile extrusion or box".into()),
    }
}

pub(super) fn solve(mut edit: Edit<'_>, args: &Value) -> Result<(Value, Session)> {
    if edit.selected.len() != 1 || args.get("parts").is_none() {
        return Err("select exactly one named part".into());
    }
    let by: f64 = arg(args, "byMm")?;
    if !by.is_finite() || by == 0. {
        return Err("byMm must be a nonzero signed change in millimetres".into());
    }
    let i = edit.selected[0];
    let change = modify(&mut edit.scene.parts[i].shape, args, by / 1000.)?;
    let (scene, checked) = candidate(edit.scene)?;
    let report = verify::measure(edit.meshes[i], checked.meshes()[i], &change, by)?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"extension":report}),
        checked,
    ))
}
