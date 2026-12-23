//! Fit one literal input against registered world points. Neither the holdout
//! observations nor acceptance checks are available to the scalar search.
mod search;

use super::{build, BTreeMap, Candidate, Result, Session};
use crate::{
    inspect::import,
    operations::{delivery, surface_error::Check, verify_surfaces},
    params,
};
use serde::Deserialize;
use serde_json::{json, Value};

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 32;

pub(super) fn schema() -> Value {
    let mut groups =
        verify_surfaces::descriptors()[0]["inputSchema"]["properties"]["checks"].take();
    groups["description"] = json!("Fixed world XYZ points by part name. Each group uses its own unit for points and tolerance.");
    let mut verify = groups.clone();
    verify["description"] = json!("Independent observations checked only on the winner. Both targets and verify must pass on native and Packed geometry.");
    json!({
        "type":"object","additionalProperties":false,
        "description":"Recover a single continuous dimension. Minimize target point RMS on native geometry by bounded golden-section search. Supply a valid interval with one minimum. Use as the only transaction step. Report includes initial, value, evaluations, initialRmsMm, rmsMm, targets and optional verify.",
        "required":["parameter","min","max","targets"],
        "properties":{
            "parameter":{"type":"string","description":"Literal numeric parameter, in its declared units. Initial override or default must lie within bounds."},
            "min":{"type":"number"},"max":{"type":"number"},
            "maxEvaluations":{"type":"integer","minimum":6,"maximum":MAX_LIMIT,"default":DEFAULT_LIMIT},
            "targets":groups,
            "verify":verify
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Fit {
    parameter: String,
    min: f64,
    max: f64,
    targets: Value,
    #[serde(default = "limit")]
    max_evaluations: usize,
}

fn limit() -> usize {
    DEFAULT_LIMIT
}

fn score(s: &Session, targets: &[Check]) -> Result<f64> {
    let meshes = s.meshes();
    let mut squared = 0.;
    let mut count = 0;
    for target in targets {
        let result = target.native(&meshes, false)?;
        let rms = result["rmsErrorMm"].as_f64().ok_or("invalid surface RMS")?;
        squared += rms * rms * target.points.len() as f64;
        count += target.points.len();
    }
    Ok((squared / count as f64).sqrt())
}

pub(super) fn fit(
    input: &Session,
    args: &Value,
    mut overrides: BTreeMap<String, f64>,
    mut raw: Value,
) -> Result<Candidate> {
    let verify = raw
        .as_object_mut()
        .and_then(|m| m.remove("verify"))
        .map(verify_surfaces::parse_checks)
        .transpose()?;
    let Fit {
        parameter,
        min,
        max,
        targets,
        max_evaluations,
    } = serde_json::from_value(raw)?;
    if !(6..=MAX_LIMIT).contains(&max_evaluations) {
        return Err("fit requires 6 to 32 evaluations".into());
    }
    let default = args["parameters"][&parameter]
        .as_f64()
        .ok_or("fit requires a literal numeric recipe parameter")?;
    let initial = *overrides.get(&parameter).unwrap_or(&default);
    if min >= max || !(max - min).is_finite() || !(min..=max).contains(&initial) {
        return Err("fit bounds must increase and contain the initial value".into());
    }
    let targets = verify_surfaces::parse_checks(targets)?;
    // A parameter can also appear in an inline seed. A lock must protect
    // its initial definition across rebuilds as well as within each draft.
    let locks: Vec<String> = if args.get("scene").is_some() && args.get("lockParts").is_some() {
        let (mut plan, _) = params::resolve(args, &overrides)?;
        serde_json::from_value(plan["lockParts"].take())?
    } else {
        vec![]
    };
    let best = search::minimize(
        initial,
        min,
        max,
        max_evaluations,
        |x, previous: Option<&Candidate>| {
            overrides.insert(parameter.clone(), x);
            let candidate = build(input, args, &overrides).map_err(|mut fault| {
                fault.message = format!("fit {parameter}={x}: {}", fault.message);
                fault
            })?;
            let scene = &candidate.0.session;
            if let Some(old) = previous {
                for name in &locks {
                    if old.0.session.part(name) != scene.part(name) {
                        return Err(format!("fit changed locked part {name:?} in the seed").into());
                    }
                }
            }
            Ok((score(scene, &targets)?, candidate))
        },
    )?;
    let (mut proposal, guards) = best.candidate;
    let live = proposal.session.meshes();
    let packed = import::glb(&delivery::model(&proposal.session, &json!({}), false)?)?;
    let check = |points: &[Check]| verify_surfaces::report(Some(&live), &packed.meshes, points);
    let mut report = json!({"parameter":parameter,"initial":initial,"value":best.value,
        "evaluations":best.evaluations,"initialRmsMm":best.initial_score,"rmsMm":best.score,
        "targets":check(&targets)?});
    let mut pass = report["targets"]["pass"] == true;
    if let Some(points) = verify {
        report["verify"] = check(&points)?;
        pass &= report["verify"]["pass"] == true;
    }
    proposal.report["fit"] = report;
    proposal.report["pass"] = json!(pass);
    Ok((proposal, guards))
}
