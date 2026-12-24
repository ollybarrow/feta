//! Fit only to registered target points. Final guards and holdouts veto
//! the winner without contributing to the search.
mod joint;
mod search;
mod spec;

use super::{build, BTreeMap, Candidate, Result, Session};
use crate::{
    inspect::import,
    model::math::{scale, sub},
    operations::{
        delivery,
        surface_error::{self, Check},
        verify_surfaces,
    },
    params,
};
use serde_json::{json, Value};
pub(super) use spec::schema;
use spec::{Axis, Fit};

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

// Preserve direction through zero error, including across a fitted wall.
// Each XYZ triplet contributes one squared distance to the scalar objective.
fn residuals(session: &Session, targets: &[Check]) -> Result<Vec<f64>> {
    let meshes = session.meshes();
    let mut out = Vec::new();
    for target in targets {
        let mesh = meshes
            .iter()
            .find(|m| m.name == target.name)
            .ok_or_else(|| format!("unknown part {:?}", target.name))?;
        let nearest = surface_error::closest(mesh, &target.points)?;
        for (&p, (_, q)) in target.points.iter().zip(nearest) {
            out.extend(scale(sub(p, q), 1000.));
        }
    }
    Ok(out)
}

pub(super) fn fit(
    input: &Session,
    args: &Value,
    mut overrides: BTreeMap<String, f64>,
    raw: Value,
) -> Result<Candidate> {
    let Fit {
        axes,
        initial,
        limit,
        targets,
        verify,
    } = spec::parse(args, &overrides, raw)?;
    // A parameter can also appear in an inline seed. A lock must protect
    // its initial definition across rebuilds as well as within each draft.
    let locks: Vec<String> = if args.get("scene").is_some() && args.get("lockParts").is_some() {
        let (mut plan, _) = params::resolve(args, &overrides)?;
        serde_json::from_value(plan["lockParts"].take())?
    } else {
        vec![]
    };
    let mut rebuild = |x: &[f64], previous: Option<&Candidate>| -> Result<Candidate> {
        for (a, &value) in axes.iter().zip(x) {
            overrides.insert(a.parameter.clone(), value);
        }
        let candidate = build(input, args, &overrides).map_err(|mut fault| {
            let trial = axes
                .iter()
                .map(|a| format!("{}={}", a.parameter, overrides[&a.parameter]))
                .collect::<Vec<_>>()
                .join(", ");
            fault.message = format!("fit {trial}: {}", fault.message);
            fault
        })?;
        if let Some(old) = previous {
            for name in &locks {
                if old.0.session.part(name) != candidate.0.session.part(name) {
                    return Err(format!("fit changed locked part {name:?} in the seed").into());
                }
            }
        }
        Ok(candidate)
    };
    let ((mut proposal, guards), mut report) = if let [a] = axes.as_slice() {
        let best = search::minimize(initial[0], a.min, a.max, limit, |x, prior| {
            let candidate = rebuild(&[x], prior)?;
            Ok((score(&candidate.0.session, &targets)?, candidate))
        })?;
        (
            best.candidate,
            json!({"parameter":a.parameter,"initial":initial[0],"value":best.value,
            "evaluations":best.evaluations,"initialRmsMm":best.initial_score,"rmsMm":best.score}),
        )
    } else {
        joint::minimize(&axes, &initial, limit, |x, prior| {
            let candidate = rebuild(x, prior)?;
            Ok((residuals(&candidate.0.session, &targets)?, candidate))
        })?
    };
    let live = proposal.session.meshes();
    let packed = import::glb(&delivery::model(&proposal.session, &json!({}), false)?)?;
    let check = |points: &[Check]| verify_surfaces::report(Some(&live), &packed.meshes, points);
    report["targets"] = check(&targets)?;
    let mut pass = report["targets"]["pass"] == true;
    if let Some(points) = verify {
        report["verify"] = check(&points)?;
        pass &= report["verify"]["pass"] == true;
    }
    proposal.report["fit"] = report;
    proposal.report["pass"] = json!(pass);
    Ok((proposal, guards))
}
