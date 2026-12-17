//! Measure the generated mesh. Unit hints are diagnostic and never change geometry.
use super::{tool, Fault, Session};
use crate::{
    collision::bvh::Bounds,
    model::{
        math::{scale, sub, V},
        Unit,
    },
};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) fn descriptors() -> Vec<Value> {
    let mut unit = crate::protocol::schema()["properties"]["unit"].clone();
    unit["default"] = json!("mm");
    unit["description"] = json!("Length unit for the measurement, expectedSize and tolerance.");
    vec![tool(
        "check_scale",
        "Measure world XYZ bounds of the active scene or one part. Supply expectedSize to check dimensions and flag possible unit errors. Never changes geometry.",
        json!({
            "part":{"type":"string","minLength":1,"maxLength":128},
            "unit":unit,
            "expectedSize":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","exclusiveMinimum":0},
                "description":"Expected full lengths in X, Y, Z order."},
            "tolerance":{"type":"number","minimum":0,
                "description":"Absolute allowance per axis. Requires expectedSize. Omit for 0.001% of each expected length."}
        }),
        &[],
    )]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Check {
    part: Option<String>,
    unit: Option<Unit>,
    expected_size: Option<V>,
    tolerance: Option<f64>,
}

// A unit mix-up should explain all three lengths with the same multiplier.
fn possible_mismatch(size: V, expected: V) -> Option<(Unit, Unit, f64)> {
    const UNITS: [Unit; 4] = [Unit::M, Unit::Cm, Unit::Mm, Unit::In];
    for interpreted in UNITS {
        for intended in UNITS {
            let factor = intended.metres() / interpreted.metres();
            if interpreted != intended
                && (0..3).all(|i| (size[i] * factor - expected[i]).abs() <= 0.01 * expected[i])
            {
                return Some((interpreted, intended, factor));
            }
        }
    }
    None
}

pub(super) fn run(s: &Session, _op: &str, args: Value) -> Result<Value, Fault> {
    let check: Check = serde_json::from_value(args)?;
    let unit = check.unit.unwrap_or(Unit::Mm);
    if check
        .expected_size
        .is_some_and(|v| v.iter().any(|&x| x <= 0.))
    {
        return Err("expectedSize must contain three positive lengths".into());
    }
    if check
        .tolerance
        .is_some_and(|t| t < 0. || check.expected_size.is_none())
    {
        return Err("tolerance must be nonnegative and requires expectedSize".into());
    }

    let mut meshes = s.meshes();
    if let Some(name) = &check.part {
        if !crate::model::valid_name(name) {
            return Err("invalid part name".into());
        }
        meshes.retain(|mesh| &mesh.name == name);
        if meshes.is_empty() {
            return Err(format!("unknown part {name:?}").into());
        }
    }
    if meshes.is_empty() {
        return Err("check_scale requires a scene with geometry".into());
    }
    let bounds = Bounds::of(meshes.into_iter().flat_map(|mesh| {
        mesh.indices
            .iter()
            .map(move |&i| mesh.positions[i as usize].map(f64::from))
    }));
    let convert = |v| scale(v, unit.metres().recip());
    let metres = sub(bounds.high, bounds.low);
    let size = convert(metres);
    let mut report = json!({
        "part":check.part, "unit":unit, "bounds":[convert(bounds.low),convert(bounds.high)],
        "size":size, "sizeM":metres, "sizeMm":scale(metres,1000.), "pass":null, "warnings":[]
    });

    if let Some(expected) = check.expected_size {
        let tolerance = check
            .tolerance
            .map_or_else(|| scale(expected, 1e-5), |t| [t; 3]);
        let delta = sub(size, expected);
        let pass = (0..3).all(|i| delta[i].abs() <= tolerance[i]);
        report["expectedSize"] = json!(expected);
        report["toleranceByAxis"] = json!(tolerance);
        report["delta"] = json!(delta);
        report["pass"] = json!(pass);
        if !pass {
            if let Some((interpreted, intended, factor)) = possible_mismatch(size, expected) {
                report["possibleUnitMismatch"] =
                    json!({"interpretedAs":interpreted,"intended":intended});
                report["suggestedMultiplier"] = json!(factor);
                report["warnings"] = json!(["A unit conversion explains all three spans within 1%. Confirm the original unit and reload the original geometry with that unit."]);
            } else {
                report["warnings"] = json!(["Check each axis against delta (measured minus expected), including part selection and orientation."]);
            }
        }
    } else {
        let span = metres.into_iter().fold(0., f64::max);
        if !(f64::from(0.0001_f32)..10.).contains(&span) {
            report["warnings"] = json!(["Largest span is below 0.1 mm or at least 10 m. Confirm the source unit and supply expectedSize to check scale."]);
        }
    }
    Ok(report)
}
