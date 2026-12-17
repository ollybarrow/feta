mod issues;

use super::{json, source, variants, Fault, Session, Value};
use crate::{
    operations::{self, vision::Inspection},
    project,
};
pub(super) use issues::findings;
use issues::same_issue;

pub(super) struct Gates {
    measurements: variants::Assessment,
    visual: Option<Inspection>,
    pub objectives: Value,
    pub directions: Vec<f64>,
    pub requirements: Value,
}

impl Gates {
    pub fn new(a: &Value, review: bool, rank: bool) -> Result<Self, Fault> {
        let mut fixed = json!({});
        for key in [
            "requirements",
            "manufacture",
            "loadCase",
            "densityGcm3",
            "costPerKg",
        ] {
            if let Some(v) = a.get(key) {
                fixed[key] = v.clone();
            }
        }
        if review && fixed.get("manufacture").is_none() {
            fixed["manufacture"] = json!({"wallMm":0.8,"overhangDeg":45});
        }
        let objectives = if rank {
            a.get("objectives")
                .cloned()
                .unwrap_or(json!([{"metric":"volume_mm3","direction":"min"}]))
        } else {
            json!([])
        };
        if rank && objectives.as_array().is_none_or(Vec::is_empty) {
            return Err("provide at least one objective or omit objectives".into());
        }
        fixed["objectives"] = objectives.clone();
        let measurements = variants::Assessment::new(fixed)?;
        let directions = objectives
            .as_array()
            .unwrap()
            .iter()
            .map(|c| if c["direction"] == "min" { 1. } else { -1. })
            .collect();
        let visual = a
            .get("visual")
            .cloned()
            .or_else(|| review.then(|| json!({})));
        let visual = visual.map(Inspection::new).transpose()?;
        Ok(Self {
            measurements,
            visual,
            directions,
            objectives,
            requirements: a.get("requirements").cloned().unwrap_or(json!([])),
        })
    }

    pub fn evaluate(&mut self, model: &Session, review: bool) -> Result<(Value, Vec<f64>), Fault> {
        let (mut report, scores) = self.measurements.measure(model, review)?;
        if let Some(inspection) = &mut self.visual {
            let visual = inspection.evaluate(model)?;
            if visual["pass"] != true {
                report["pass"] = json!(false);
            }
            report["visual"] = visual;
        }
        Ok((report, scores))
    }
}

pub(super) fn review(s: &Session, op: &str, a: Value) -> Result<Value, Fault> {
    let mut gates = Gates::new(&a, true, false)?;
    let mut session = project::session(&source(s, &a)?)?;
    let (mut report, _) = gates.evaluate(&session, true)?;
    let mut issues = findings(&report);
    if let Some(scene) = a.get("baseline") {
        let baseline = project::session(&source(s, &json!({"scene":scene}))?)?;
        let (before, _) = gates.evaluate(&baseline, true)?;
        let prior = findings(&before);
        for issue in &mut issues {
            issue["regression"] = json!(!prior.iter().any(|old| same_issue(issue, old)));
        }
        report["baseline"] =
            json!({"pass":before["pass"],"checks":before["checks"],"findings":prior});
    }
    report["physicalStatus"] = json!("unmeasured");
    for (key, operation) in [
        ("physical", "validate_physical_prototype"),
        ("team", "run_engineering_team"),
    ] {
        if let Some(input) = a.get(key) {
            if !input.is_object()
                || ["scene", "backend", "ifRevision"]
                    .iter()
                    .any(|&k| input.get(k).is_some())
            {
                return Err(format!("{key} must use this scene and local checks only").into());
            }
            let mut result = operations::run(&mut session, operation, input.clone())?;
            result.as_object_mut().unwrap().remove("revision");
            let pass = result["pass"] == true;
            if !pass {
                report["pass"] = json!(false);
                issues.push(json!({"code":key,"recommendation":format!("Resolve the incomplete or failed {key} checks and rerun.")}));
            }
            if key == "physical" {
                report["physicalStatus"] = json!(if pass { "passed" } else { "failed" });
            }
            report[key] = result;
        }
    }
    report["findings"] = json!(issues);
    report["status"] = json!(if report["pass"] == true {
        "checks_passed"
    } else {
        "needs_review"
    });
    if op == "investigate_failure" {
        let mut args = a;
        let fields = args.as_object_mut().unwrap();
        fields.remove("baseline");
        fields.remove("scene");
        fields.remove("physical");
        report["retest"] = json!({"op":"review_like_engineer","args":args});
        report["retestInstructions"] = json!("Supply the revised scene or load it first. Repeat any physical measurements on the new prototype.");
    }
    Ok(report)
}
