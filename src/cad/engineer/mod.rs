//! Search the permitted CAD inputs, rebuilding each candidate from the same
//! immutable source. Only the exact candidate that passed can be published.
mod candidate;
mod checks;
mod plan;
mod search;

use super::{output_directory, publish, read_json, Fault};
use candidate::evaluate;
use plan::Plan;
use search::{Score, Search};
use serde_json::{json, Value};
use std::{fs, path::Path};

const HELP: &str = "feta engineer DESIGN.json PLAN.json -o NEW_DIR
Try bounded CAD parameter changes until all dimension, manufacturing and motion checks pass.
The plan names variables with min, max and step. See docs/engineering-loop.md.";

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
