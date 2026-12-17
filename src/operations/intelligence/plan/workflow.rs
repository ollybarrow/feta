//! Versioned, portable plans. The only authority for tool selection, ordering
//! and prerequisites is the local recipe below, even for a plan read from disk.
use super::{validate_scope, Fault, Session};
use crate::{operations, protocol};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Inputs = BTreeMap<String, Map<String, Value>>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Step {
    id: String,
    tool: String,
    depends_on: Vec<String>,
    args: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Workflow {
    version: u32,
    pub(super) brief: String,
    pub(super) requirements: Vec<String>,
    pub(super) domains: Vec<String>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    workflow: Workflow,
    #[serde(default)]
    inputs: Inputs,
}

fn graph(domains: &[String]) -> Vec<Step> {
    let has = |name: &str| domains.iter().any(|d| d == name);
    let mut steps = Vec::new();
    let mut add = |id: &str, tool: &str, deps: &[&str]| {
        steps.push(Step {
            id: id.into(),
            tool: tool.into(),
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
            args: Map::new(),
        });
    };

    // A checked board, solved mates and routed wires each feed their result
    // to the next operation in the staging session. CAD solves sketches only.
    let mut previous = None;
    for (id, tool) in [
        ("cad", "solve_sketch"),
        ("electronics", "electronics"),
        ("mates", "assembly"),
        ("wiring", "wiring"),
    ] {
        if has(id) {
            add(id, tool, previous.as_slice());
            previous = Some(id);
        }
    }
    add("geometry", "inspect_geometry", previous.as_slice());
    add("scale", "check_scale", &["geometry"]);
    let mut checks = Vec::new();
    for (id, tool) in [
        ("assembly", "detect_interference"),
        ("tolerances", "validate_tolerances"),
        ("motion", "simulate_motion"),
        ("structural", "simulate_load"),
        ("printing", "manufacture"),
        ("disassembly", "plan_disassembly"),
        ("rendering", "inspect_views"),
    ] {
        if has(id) {
            add(id, tool, &["scale"]);
            checks.push(id);
        }
    }
    if checks.is_empty() {
        checks.push("scale");
    }
    add("review", "verify_requirements", &checks);
    steps
}

pub(super) fn plan(
    s: &Session,
    brief: String,
    requirements: Vec<String>,
    domains: Vec<String>,
    inputs: Inputs,
) -> Result<Workflow, Fault> {
    let mut steps = graph(&domains);
    // An empty brief-specific test suite checks only that there is geometry.
    // Never convert free text into a fabricated tolerance or a load case.
    steps
        .last_mut()
        .unwrap()
        .args
        .insert("requirements".into(), json!([{"metric":"parts","min":1}]));
    let mut workflow = Workflow {
        version: 1,
        brief,
        requirements,
        domains,
        steps,
    };
    workflow.bind(s, inputs)?;
    Ok(workflow)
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

    fn bind(&mut self, s: &Session, mut inputs: Inputs) -> Result<(), Fault> {
        for step in &mut self.steps {
            if let Some(args) = inputs.remove(&step.id) {
                step.args.extend(args);
            }
            // Forbid paths, replacement scenes, repair and artifact controls.
            // Only the outer operation can pin a revision.
            for key in [
                "dir",
                "path",
                "scene",
                "repair",
                "autoCorrect",
                "images",
                "includeModel",
                "ifRevision",
            ] {
                if step.args.contains_key(key) {
                    return Err(format!("workflow step {} cannot set {key}", step.id).into());
                }
            }
            let args = Value::Object(std::mem::take(&mut step.args));
            step.args = operations::validate_arguments(s, &step.tool, args, true)?;
        }
        if let Some(id) = inputs.keys().next() {
            return Err(format!("unknown workflow input step {id:?}").into());
        }
        Ok(())
    }

    pub(super) fn manual_review(&self) -> Vec<String> {
        let mut items = self.requirements.clone();
        if self.domains.iter().any(|d| d == "cad") {
            items.push("Rebuild and load the matching CAD design. The sketch solver and scene checks use independent inputs.".into());
        }
        if std::iter::once(&self.brief)
            .chain(&self.requirements)
            .any(|text| {
                let text = text.to_ascii_lowercase();
                [
                    "waterproof",
                    "water resistant",
                    "water-resistant",
                    "ingress protection",
                    "ip67",
                    "ip68",
                ]
                .iter()
                .any(|keyword| text.contains(keyword))
            })
        {
            items.push("Specify the ingress target and test the physical seals and ports. Mesh closure cannot establish water resistance.".into());
        }
        items
    }

    pub(super) fn missing_inputs(&self, s: &Session) -> Vec<Value> {
        let mut missing = Vec::new();
        // Both board and harness generators can start with no host parts.
        let first = self.steps.iter().find(|step| step.id != "cad").unwrap();
        if s.meshes().is_empty() && !matches!(first.id.as_str(), "electronics" | "wiring") {
            missing.push(json!({"id":first.id,"tool":"load","fields":["scene"],
                "message":"Load or create the model before running this step."}));
        }
        for step in &self.steps {
            let schema = &protocol::descriptor(&step.tool).unwrap()["inputSchema"];
            let fields: Vec<_> = schema["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|k| !step.args.contains_key(*k))
                .collect();
            if !fields.is_empty() {
                missing.push(json!({"id":step.id,"tool":step.tool,"fields":fields}));
            }
        }
        missing
    }
}

fn perform(
    local: &mut Session,
    step: &mut Step,
    generated: &mut bool,
) -> Result<(bool, Value), Fault> {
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
        v.len() > super::DOMAINS.len() + 3 || v.iter().any(|step| !step.is_object())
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
