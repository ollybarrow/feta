//! A scalar interval and a list of jointly fitted intervals are exclusive.
use super::{BTreeMap, Check, Result};
use crate::operations::verify_surfaces;
use serde::Deserialize;
use serde_json::{json, Value};

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 32;

pub(in super::super) fn schema() -> Value {
    let mut groups =
        verify_surfaces::descriptors()[0]["inputSchema"]["properties"]["checks"].take();
    groups["description"] = json!("Fixed world XYZ points by part name. Each group uses its own unit for points and tolerance.");
    let mut verify = groups.clone();
    verify["description"] = json!("Independent observations checked only on the winner. Both targets and verify must pass on native and Packed geometry.");
    let mut fields = json!({
        "parameter":{"type":"string","description":"Literal numeric parameter, in its declared units. Initial override or default must lie within bounds."},
        "min":{"type":"number"},"max":{"type":"number"}
    });
    let keys = ["parameter", "min", "max"];
    let item =
        json!({"type":"object","additionalProperties":false,"required":keys,"properties":fields});
    fields["parameters"] = json!({
        "type":"array","minItems":2,"maxItems":4,"items":item,
        "description":"Jointly recover distinct dimensions by bounded damped least squares starting near a solution. Read fit.values for replay overrides."
    });
    fields["maxEvaluations"] = json!({"type":"integer","minimum":6,"maximum":MAX_LIMIT,"default":DEFAULT_LIMIT,
        "description":"Total candidate builds for the entire fit, including finite differences."});
    fields["targets"] = groups;
    fields["verify"] = verify;
    json!({
        "type":"object","additionalProperties":false,
        "description":"Minimize target point RMS on native geometry. Supply parameter, min, max for one dimension (golden-section search, fit.value) or parameters for 2–4 dimensions. Use as the only transaction step. All trial geometries must be valid.",
        "required":["targets"],"properties":fields,
        "oneOf":[{"required":keys,"not":{"required":["parameters"]}},
                 {"required":["parameters"],"not":{"anyOf":[{"required":["parameter"]},{"required":["min"]},{"required":["max"]}]}}]
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Axis {
    pub parameter: String,
    pub min: f64,
    pub max: f64,
}

pub(super) struct Fit {
    pub axes: Vec<Axis>,
    pub initial: Vec<f64>,
    pub limit: usize,
    pub targets: Vec<Check>,
    pub verify: Option<Vec<Check>>,
}

pub(super) fn parse(
    args: &Value,
    overrides: &BTreeMap<String, f64>,
    mut raw: Value,
) -> Result<Fit> {
    let fields = raw.as_object_mut().ok_or("expected a fit object")?;
    let verify = fields
        .remove("verify")
        .map(verify_surfaces::parse_checks)
        .transpose()?;
    let targets =
        verify_surfaces::parse_checks(fields.remove("targets").ok_or("missing fit targets")?)?;
    let limit = fields
        .remove("maxEvaluations")
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or(DEFAULT_LIMIT);
    if !(6..=MAX_LIMIT).contains(&limit) {
        return Err("fit requires 6 to 32 evaluations".into());
    }
    let axes: Vec<Axis> = if let Some(list) = fields.remove("parameters") {
        if !fields.is_empty() {
            return Err("unexpected fields alongside fit.parameters".into());
        }
        let entries = list
            .as_array()
            .ok_or("expected an array of fit parameters")?;
        if !(2..=4).contains(&entries.len()) || !entries.iter().all(Value::is_object) {
            return Err("joint fit requires 2 to 4 parameter bounds".into());
        }
        serde_json::from_value(list)?
    } else {
        vec![serde_json::from_value(raw)?]
    };
    let mut initial = Vec::new();
    for (i, a) in axes.iter().enumerate() {
        if axes[..i].iter().any(|b| a.parameter == b.parameter) {
            return Err("fit parameters must be distinct".into());
        }
        let default = args["parameters"][&a.parameter]
            .as_f64()
            .ok_or("fit requires a literal numeric recipe parameter")?;
        let x = overrides.get(&a.parameter).copied().unwrap_or(default);
        if a.min >= a.max || !(a.max - a.min).is_finite() || !(a.min..=a.max).contains(&x) {
            return Err("fit bounds must increase and contain the initial value".into());
        }
        initial.push(x);
    }
    Ok(Fit {
        axes,
        initial,
        limit,
        targets,
        verify,
    })
}
