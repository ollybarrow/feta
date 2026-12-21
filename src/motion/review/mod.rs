//! Locate clearance failures on a baked motion timeline, without publishing a clip.
pub(super) mod samples;
use super::{
    checks::Check,
    clearance::{self, Surfaces},
    editor, Targets,
};
use crate::{
    glb,
    inspect::{import::Imported, video::Video},
    project::{self, Snapshot},
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Measure Packed geometry without producing an editor or changing the session.
pub fn native(source: &Snapshot, plan: &Value, substeps: usize) -> Result<Value, String> {
    let session = project::portable_session(source)?;
    let base = glb::packed(&session.meshes())?;
    Ok(study(&Targets::Native(source), &base, plan, substeps)?.1)
}

pub fn native_project(
    source: &Snapshot,
    plan: &Value,
    other: Option<&Value>,
    substeps: usize,
) -> Result<Value, String> {
    let session = project::portable_session(source)?;
    project(
        Targets::Native(source),
        glb::packed(&session.meshes())?,
        plan,
        other,
        substeps,
    )
}

pub fn imported_project(
    source: Imported,
    plan: &Value,
    other: Option<&Value>,
    substeps: usize,
) -> Result<Value, String> {
    let targets = Targets::Imported(source.meshes.iter().map(|m| (m.name.as_str(), m)).collect());
    project(targets, source.base, plan, other, substeps)
}

fn project(
    targets: Targets<'_>,
    base: Vec<u8>,
    plan: &Value,
    other: Option<&Value>,
    substeps: usize,
) -> Result<Value, String> {
    let (original, report) = study(&targets, &base, plan, substeps)?;
    let mut data = json!({});
    let mut review = json!({});
    review["report"] = report;
    if let Some(alt) = other {
        // Browser JSON exports write 0.0 as 0. Compare typed checks and
        // preserve the original representation in both editable plans.
        let checks = |v: &Value| {
            serde_json::from_value::<Vec<Check>>(v["checks"].clone())
                .map_err(|e| format!("invalid checks: {e}"))
        };
        if checks(alt)? != checks(plan)? {
            return Err("comparison plans need identical checks in the same order".into());
        }
        let mut candidate = alt.clone();
        candidate["checks"] = plan["checks"].clone();
        let (expanded, comparison) = study(&targets, &base, &candidate, substeps)?;
        review["alternative"]["plan"] = expanded;
        review["alternative"]["report"] = comparison;
    }
    data["plan"] = original;
    data["scene"] = Video::director_rest(base)?;
    data["review"] = review;
    Ok(data)
}

fn study(
    targets: &Targets<'_>,
    bytes: &[u8],
    spec: &Value,
    substeps: usize,
) -> Result<(Value, Value), String> {
    if !(1..=16).contains(&substeps) {
        return Err("use 1..16 substeps".into());
    }
    let (literal, plan, rig) = editor::prepare(targets, spec.clone())?;
    let mut tests = BTreeMap::new();
    for (i, check) in plan.checks.iter().enumerate() {
        if let Check::Clearance { a, b, min, probe } = check {
            tests.insert(i, Surfaces::new(targets, a, b, *min, *probe)?);
        }
    }
    if tests.is_empty() {
        return Err("review requires at least one clearance check".into());
    }
    let rig = samples::refine(&plan, rig, substeps)?;
    let n = rig.times.len();
    if n * tests.len() > 32_000 {
        return Err("reduce clearance checks or timing to <=32000 track samples".into());
    }
    let mut history = vec![Vec::new(); plan.checks.len()];
    clearance::visit(targets, bytes, &rig, &mut tests, Some(&mut history))?;
    let tracks: Vec<_> = tests
        .into_iter()
        .map(|(i, test)| samples::track(i, test, std::mem::take(&mut history[i])))
        .collect();
    let profile = match targets {
        Targets::Native(_) => "packed",
        Targets::Imported(_) => "source",
    };
    let mut report = json!({"profile":profile,"duration":plan.duration,"substeps":substeps,
        "times":rig.times,"sampleCount":n,"clearancePass":tracks.iter().all(|tr|tr["pass"]==true)});
    report["tracks"] = Value::Array(tracks);
    Ok((literal, report))
}
