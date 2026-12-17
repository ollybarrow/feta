//! Evaluate one candidate on a private copy and retain only passing geometry.
use super::{checks, plan::Plan, search::Trial, Fault};
use crate::{
    cad::{decode, write_bundle, History, Options},
    manufacture, motion,
    project::Snapshot,
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default)]
pub(super) struct Findings {
    pub(super) failures: Vec<Value>,
    pub(super) penalty: f64,
}

impl Findings {
    fn fail(&mut self, kind: &str, reason: &str, penalty: f64) {
        self.failures.push(json!({"kind":kind,"reason":reason}));
        self.penalty += penalty;
    }

    fn manufacturing(&mut self, report: &Value) {
        let wall = report["wall_mm"].as_f64().unwrap();
        for part in report["parts"].as_array().unwrap() {
            for issue in part["issues"].as_array().unwrap() {
                let issue = issue.as_str().unwrap();
                let penalty = match issue {
                    "thin_wall" => part["min_wall_mm"]
                        .as_f64()
                        .map_or(1., |v| ((wall - v) / wall).clamp(0., 1.)),
                    "overhang" => part["overhang_area_mm2"]
                        .as_f64()
                        .map_or(1., |area| area / (1. + area)),
                    _ => 1.,
                };
                self.fail(
                    "manufacture",
                    &format!("{}: {issue}", part["name"]),
                    penalty,
                );
            }
        }
    }

    fn motion(&mut self, report: &Value) {
        for group in ["joints", "checks"] {
            for (i, entry) in report[group].as_array().unwrap().iter().enumerate() {
                if entry["pass"] == true {
                    continue;
                }
                let gap = entry["nearest"]["distance"].as_f64();
                let penalty = match (gap, entry["min"].as_f64()) {
                    (Some(actual), Some(min)) if min > 0. => ((min - actual) / min).clamp(0., 1.),
                    _ => 1.,
                };
                let kind = entry["kind"].as_str().unwrap_or("limit");
                self.fail("motion", &format!("{group}[{i}] {kind}"), penalty);
            }
        }
    }
}

// Hold only the current candidate. Rejected STEP files, scenes and animations
// never escape into the results directory.
pub(super) fn evaluate(
    plan: &Plan,
    source: &Value,
    trial: &Trial,
    row: &mut Value,
    dir: &Path,
) -> Result<Findings, Fault> {
    let mut options = Options::default();
    for (key, &value) in &trial.parameters {
        if source["parameters"][key].as_f64() != Some(value) {
            options.overrides.insert(key.clone(), value);
        }
    }
    let mut history = History::new(source.clone(), options).map_err(|mut err| {
        // An otherwise valid source can hit e.g. a negative derived radius
        // or division by zero when probing the next value. Only this phase
        // treats an invalid probe as a failed trial rather than bad input.
        if trial.parent.is_some() && err.code == "invalid_request" {
            err.code = "invalid_candidate".into();
        }
        err
    })?;
    checks::validate_outputs(&plan.checks, &history.report["outputs"])?;
    let step = history.build("step")?;
    let mut findings = Findings::default();
    let checks = checks::evaluate(&plan.checks, &history.report["parts"])?;
    for c in &checks {
        if c["pass"] != true {
            findings.fail(
                "measurement",
                c["label"].as_str().unwrap(),
                c["penalty"].as_f64().unwrap(),
            );
        }
    }
    row["checks"] = Value::Array(checks);
    if !findings.failures.is_empty() && plan.motion.is_none() && plan.manufacture.is_none() {
        return Ok(findings);
    }

    let scene = decode(&step, "step", plan.tolerance_mm)?;
    if let Some(m) = &plan.manufacture {
        let report = manufacture::screen(&scene, m.wall_mm, m.overhang_deg)?;
        findings.manufacturing(&report);
        row["manufacture"] = report;
    }
    let mut animation = None;
    if let Some(m) = &plan.motion {
        // Import splits disjoint solids and renames components. Moving just
        // the first component under the original name could hide a collision.
        let parts = history.report["parts"]
            .as_array()
            .ok_or("missing CAD outputs")?;
        let meshes = scene.meshes();
        if parts.len() != meshes.len()
            || parts.iter().any(|part| {
                part["solids"] != 1 || !meshes.iter().any(|mesh| part["name"] == mesh.name)
            })
        {
            return Err(Fault{
                code:"invalid_candidate".into(),
                message:"motion requires one solid per output with its original name after STEP import. Select individual bodies for motion checks".into(),
                report:Some(history.report["parts"].take()),
            });
        }
        let snapshot = Snapshot {
            scene: scene.scene(),
            groups: BTreeMap::new(),
        };
        let mut output = motion::animate(&snapshot, m, &BTreeMap::new(), false, false)?;
        let evidence = output.report["attempts"][0].take();
        findings.motion(&evidence);
        row["motion"] = evidence;
        animation = output.model;
        if animation.is_none() && findings.failures.is_empty() {
            return Err("motion did not produce a verified clip".into());
        }
    }
    if findings.failures.is_empty() {
        write_bundle(dir, &mut history, &step, &scene, plan.tolerance_mm)?;
        if let Some(bytes) = animation {
            fs::write(dir.join("motion.glb"), bytes)?;
        }
    }
    Ok(findings)
}
