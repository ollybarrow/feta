use super::{
    graph, json, operations, validate_scope, Deserialize, Fault, Inputs, Session, Step, Value,
    Workflow,
};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    workflow: Workflow,
    #[serde(default)]
    inputs: Inputs,
}

impl Workflow {
    fn validate_graph(&self) -> Result<(), Fault> {
        validate_scope(&self.brief, &self.requirements, &self.domains)?;
        let expected = graph(&self.domains);
        if self.version != 1
            || self.steps.len() != expected.len()
            || self
                .steps
                .iter()
                .zip(expected)
                .any(|(a, b)| a.id != b.id || a.tool != b.tool || a.depends_on != b.depends_on)
        {
            return Err(
                "unexpected workflow version, steps or dependencies. Regenerate with plan_design"
                    .into(),
            );
        }
        Ok(())
    }
}

fn perform(
    local: &mut Session,
    step: &mut Step,
    generated: &mut bool,
) -> Result<(bool, Value), Fault> {
    // Return numerical evidence in the workflow. Ask for the diagnostic
    // image separately so saved reports never accumulate inline PNGs.
    if step.tool == "visual_review" {
        step.args.insert("images".into(), json!(false));
    }
    let args = Value::Object(std::mem::take(&mut step.args));
    let mut result = operations::run(local, &step.tool, args)?;
    // Measurement-only operations have no pass flag. Interference and
    // motion report their verdicts differently from the other checks.
    let pass = match step.tool.as_str() {
        "inspect_geometry" | "solve_sketch" => true,
        "check_scale" => result["pass"] != false,
        "detect_interference" => {
            if result["surfaceOnly"]
                .as_array()
                .is_some_and(|parts| !parts.is_empty())
            {
                result["warning"] = json!("Solid clearance requires closed, consistently oriented parts. Inspect surfaceOnly.");
                false
            } else {
                result["count"] == 0
            }
        }
        "simulate_motion" => result["report"]["pass"] == true,
        _ => result["pass"] == true,
    };
    if matches!(step.tool.as_str(), "electronics" | "assembly" | "wiring") {
        let fields = result.as_object_mut().ok_or("invalid engineering result")?;
        fields.remove("exploded");
        fields.remove("plan");
        let scene = fields.remove("scene").ok_or("missing engineering scene")?;
        if pass {
            local.load(serde_json::from_value(scene)?)?;
            *generated = true;
        }
    }
    Ok((pass, result))
}

pub(in crate::operations::intelligence) fn execute(
    s: &Session,
    args: Value,
) -> Result<Value, Fault> {
    if args["workflow"]["steps"].as_array().is_none_or(|v| {
        v.len() > super::super::DOMAINS.len() + 3 || v.iter().any(|step| !step.is_object())
    }) {
        return Err("expected the workflow object from plan_design".into());
    }
    let Run {
        mut workflow,
        inputs,
    } = serde_json::from_value(args)?;
    workflow.validate_graph()?;
    workflow.bind(s, inputs)?;
    let missing = workflow.missing_inputs(s);
    let mut local = Session::default();
    local.load(s.scene())?;
    local.revision = s.revision;
    let mut complete = BTreeSet::new();
    let mut failed = false;
    let mut generated = false;
    let mut reports = Vec::new();
    for step in &mut workflow.steps {
        let blocked: Vec<_> = step
            .depends_on
            .iter()
            .filter(|d| !complete.contains(*d))
            .collect();
        let mut row = json!({"id": step.id,"tool":step.tool});
        let status = if !blocked.is_empty() {
            row["blockedBy"] = json!(blocked);
            "blocked"
        } else if missing.iter().any(|m| m["id"] == step.id) {
            "needs_input"
        } else {
            match perform(&mut local, step, &mut generated) {
                Ok((pass, result)) => {
                    row["result"] = result;
                    if pass {
                        complete.insert(step.id.clone());
                        "completed"
                    } else {
                        "failed"
                    }
                }
                Err(e) => {
                    row["error"] = json!(e);
                    "failed"
                }
            }
        };
        failed |= status == "failed";
        row["status"] = json!(status);
        reports.push(row);
    }
    let status = if failed {
        "failed"
    } else if !missing.is_empty() {
        "needs_input"
    } else {
        "completed"
    };
    let mut report = json!({"status":status, "steps":reports, "missingInputs":missing,
        "brief":workflow.brief, "manualReview":workflow.manual_review(),
        "scope":"Only the structured checks ran. Review the brief and text requirements separately. Physical performance requires testing."});
    if status == "completed" {
        if generated {
            report["scene"] = json!(local.scene());
        }
        report["nextTools"] = if generated {
            json!(["load", "preview", "export"])
        } else {
            json!(["preview", "export"])
        };
    }
    Ok(report)
}
