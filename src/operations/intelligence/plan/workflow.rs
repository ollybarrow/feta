//! Versioned, portable plans. The only authority for tool selection, ordering
//! and prerequisites is the local recipe below, even for a plan read from disk.
mod runner;
use super::{validate_scope, Fault, Session};
use crate::{operations, protocol};
pub(in crate::operations::intelligence) use runner::execute;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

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
        ("visual", "visual_review"),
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
                "annotate",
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
