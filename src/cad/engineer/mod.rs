//! Search the permitted CAD inputs, rebuilding each candidate from the same
//! immutable source. Only the exact candidate that passed can be published.
mod checks;
mod search;

use super::{
    check_tolerance, decode, output_directory, publish, read_json, write_bundle, Fault, History,
    Options,
};
use crate::{manufacture, motion, project::Snapshot};
use search::{Range, Score, Search, Trial};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

const HELP: &str = "feta engineer DESIGN.json PLAN.json -o NEW_DIR
Try bounded CAD parameter changes until all dimension, manufacturing and motion checks pass.
The plan names variables with min, max and step. See docs/engineering-loop.md.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manufacturing {
    wall_mm: f64,
    overhang_deg: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    variables: BTreeMap<String, Range>,
    #[serde(default = "default_attempts")]
    max_attempts: usize,
    #[serde(default = "default_tolerance")]
    tolerance_mm: f64,
    #[serde(default)]
    checks: Vec<checks::Check>,
    manufacture: Option<Manufacturing>,
    motion: Option<Value>,
}

fn default_attempts() -> usize {
    12
}
fn default_tolerance() -> f64 {
    crate::reverse::DEFAULT_MM
}

impl Plan {
    fn parse(raw: &Value) -> Result<Self, Fault> {
        if !raw.is_object()
            || raw["checks"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| !x.is_object()))
            || raw["variables"]
                .as_object()
                .is_some_and(|obj| obj.values().any(|x| !x.is_object()))
            || ["manufacture", "motion"]
                .iter()
                .any(|key| raw.get(*key).is_some_and(|v| !v.is_object()))
        {
            return Err("expected an engineering plan with object entries".into());
        }
        let plan: Self = serde_json::from_value(raw.clone())?;
        if !(1..=32).contains(&plan.max_attempts) || plan.checks.len() > 128 {
            return Err("expected 1 to 32 attempts and at most 128 CAD checks".into());
        }
        if plan.checks.is_empty() && plan.manufacture.is_none() && plan.motion.is_none() {
            return Err("provide CAD checks, a manufacturing screen or motion checks".into());
        }
        check_tolerance(plan.tolerance_mm)?;
        checks::validate(&plan.checks)?;
        if let Some(m) = &plan.manufacture {
            manufacture::validate_limits(m.wall_mm, m.overhang_deg)?;
        }
        if let Some(m) = &plan.motion {
            if ["edits", "dimensions", "constraints", "repairs"]
                .iter()
                .any(|key| m.get(*key).is_some())
            {
                return Err(
                    "engineering motion cannot change the tested geometry or supply repairs".into(),
                );
            }
            if m["checks"].as_array().is_none_or(Vec::is_empty) {
                return Err(
                    "engineering motion requires at least one explicit motion check".into(),
                );
            }
        }
        Ok(plan)
    }
}

#[derive(Default)]
struct Findings {
    failures: Vec<Value>,
    penalty: f64,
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
fn evaluate(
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

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({"usage":HELP}));
    }
    let [input, plan_file, flag, output] = args else {
        return Err(HELP.into());
    };
    if flag != "-o" {
        return Err(HELP.into());
    }
    execute(read_json(input)?, read_json(plan_file)?, Path::new(output))
}

pub(super) fn execute(source: Value, raw_plan: Value, dest: &Path) -> Result<Value, Fault> {
    let parent = output_directory(dest)?;
    if dest.try_exists()? {
        return Err("choose a new engineering directory".into());
    }
    let tmp = tempfile::Builder::new()
        .prefix(".feta-engineer-")
        .tempdir_in(parent)?;
    let dir = tmp.path();
    let mut report = evaluate_plan(&source, &raw_plan, dir)?;
    report["dir"] = json!(dest);
    report["report"] = json!(dest.join("report.json"));
    if report["pass"] == true {
        fs::write(dir.join("plan.json"), serde_json::to_vec(&raw_plan)?)?;
        fs::write(dir.join("source.json"), serde_json::to_vec(&source)?)?;
    }
    fs::write(dir.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    publish(tmp, dest)?;
    let summary = report.as_object_mut().unwrap();
    for key in ["attempts", "max_attempts", "tolerance_mm"] {
        summary.remove(key);
    }
    if report["pass"] != true {
        return Err(Fault {
            code: "engineering_failed".into(),
            message: format!(
                "No design passed after {} attempts. See {}/report.json",
                report["attempt_count"],
                dest.display()
            ),
            report: Some(report),
        });
    }
    Ok(report)
}

// Both transports evaluate the same immutable plan. Only passing candidates
// write geometry and all output remains private until the caller publishes it.
pub(super) fn evaluate_plan(source: &Value, raw_plan: &Value, dir: &Path) -> Result<Value, Fault> {
    let mut plan = Plan::parse(raw_plan)?;
    let mut search = Search::new(std::mem::take(&mut plan.variables), &source["parameters"])?;
    let mut attempts = Vec::new();
    let mut accepted = None;
    let mut stop = "max_attempts";
    for number in 1..=plan.max_attempts {
        let Some(trial) = search.next() else {
            stop = "search_exhausted";
            break;
        };
        let mut row = json!({"attempt":number,"parent":trial.parent.map(|p|p+1),"method":trial.method,
            "parameters":trial.parameters,"checks":[]});
        let score = match evaluate(&plan, source, &trial, &mut row, dir) {
            Ok(findings) => {
                let score = Score {
                    failures: findings.failures.len(),
                    penalty: findings.penalty,
                };
                row["failures"] = Value::Array(findings.failures);
                row["penalty"] = json!(score.penalty);
                score
            }
            Err(e)
                if matches!(
                    e.code.as_str(),
                    "dimension_constraint" | "sketch_conflict" | "cad_kernel" | "invalid_candidate"
                ) || (number > 1 && e.code == "sketch_underconstrained") =>
            {
                let penalty = match (e.code.as_str(), e.report.as_ref()) {
                    ("dimension_constraint", Some(c)) => {
                        let a = c["left"].as_f64().unwrap();
                        let b = c["right"].as_f64().unwrap();
                        ((a - b).abs() / b.abs().max(1.)).clamp(1e-12, 1e12)
                    }
                    ("sketch_conflict", Some(c)) => c["max_residual"].as_f64().unwrap_or(1.),
                    _ => 1.,
                };
                row["failures"] = json!([{"kind":e.code,"reason":e.message,"details":e.report}]);
                row["penalty"] = json!(penalty);
                Score {
                    failures: usize::MAX,
                    penalty,
                }
            }
            Err(e) => return Err(e),
        };
        row["pass"] = json!(score.failures == 0);
        attempts.push(row);
        if score.failures == 0 {
            accepted = Some(trial.parameters);
            stop = "passed";
            break;
        }
        search.record(trial, score);
    }
    let pass = accepted.is_some();
    let count = attempts.len();
    Ok(
        json!({"pass":pass,"repaired":pass && count>1,"attempt_count":count,
        "stop_reason":stop,"accepted_parameters":accepted,"attempts":attempts,
        "tolerance_mm":plan.tolerance_mm,"max_attempts":plan.max_attempts}),
    )
}
