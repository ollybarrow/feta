mod intent;
use intent::infer;
mod workflow;

use super::{text, Fault, Session};
use serde::Deserialize;
use serde_json::{json, Value};
pub(super) use workflow::execute;

pub(super) const DOMAINS: &[&str] = &[
    "cad",
    "assembly",
    "mates",
    "tolerances",
    "disassembly",
    "electronics",
    "wiring",
    "motion",
    "structural",
    "printing",
    "rendering",
    "visual",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    brief: String,
    #[serde(default)]
    requirements: Vec<String>,
    domains: Option<Vec<String>>,
    #[serde(default)]
    inputs: workflow::Inputs,
}

fn validate_scope(brief: &str, requirements: &[String], domains: &[String]) -> Result<(), Fault> {
    text(brief, "brief", 4096)?;
    if requirements.len() > 32 {
        return Err("provide at most 32 acceptance criteria".into());
    }
    for criterion in requirements {
        text(criterion, "requirement", 512)?;
    }
    for (i, domain) in domains.iter().enumerate() {
        if !DOMAINS.contains(&domain.as_str()) || domains[..i].contains(domain) {
            return Err(format!("unknown or duplicated domain {domain:?}").into());
        }
    }
    Ok(())
}

pub(super) fn run(s: &Session, args: Value) -> Result<Value, Fault> {
    let mut req: Request = serde_json::from_value(args)?;
    let inferred = req.domains.is_none();
    let domains = req.domains.take().unwrap_or_else(|| infer(&req));
    validate_scope(&req.brief, &req.requirements, &domains)?;
    let has = |domain: &str| domains.iter().any(|d| d == domain);
    let mut steps = Vec::new();
    let mut add = |id: &str, depends: &[&str], goal: &str, tools: &[&str], role: Option<&str>| {
        let mut step = json!({"id":id,"dependsOn":depends,"goal":goal,"tools":tools});
        if let Some(role) = role {
            step["specialist"] = json!(role);
        }
        steps.push(step);
    };
    let source = s.summary();
    let scope = if source["parts"] == 0 {
        "Define part names, dimensions, constraints and measurable acceptance criteria."
    } else {
        "Inspect existing geometry and record the parts and dimensions that must remain fixed."
    };
    add("scope", &[], scope, &["schema", "inspect"], None);
    if has("cad") {
        add("model", &["scope"], "Solve the sketches in mm and rebuild the solids. Load the returned scene for inspection.",
            &["create_sketch","solve_sketch","cad_rebuild","load"], Some("cad"));
    } else {
        add(
            "model",
            &["scope"],
            "Create or edit the required parts with explicit length units and verify their extents.",
            &["put", "edit", "inspect_geometry", "check_scale"],
            Some("geometry"),
        );
    }
    let mut previous = "model";
    for (id, goal, tools, role) in [
        (
            "electronics",
            "Check board dimensions, keepouts and connector placement.",
            &["electronics"][..],
            None,
        ),
        (
            "mates",
            "Resolve assembly constraints and check the resulting placement.",
            &["assembly"],
            Some("assembly"),
        ),
        (
            "wiring",
            "Route connections and check bend limits and obstacles.",
            &["wiring"],
            None,
        ),
    ] {
        if has(id) {
            add(id, &[previous], goal, tools, role);
            previous = id;
        }
    }

    // These tests can independently inspect the same model revision.
    let mut checks = Vec::new();
    for (id, goal, tools, role) in [
        (
            "assembly",
            "Check clearance and inspect any unintended contact between parts.",
            &["detect_interference"][..],
            "assembly",
        ),
        (
            "tolerances",
            "Check the tolerance stack against the stated fit limits.",
            &["validate_tolerances"],
            "assembly",
        ),
        (
            "disassembly",
            "Check the removal order before producing an exploded view.",
            &["plan_disassembly", "exploded_view"],
            "assembly",
        ),
        (
            "motion",
            "Check joint limits, travel and sampled clearances.",
            &["simulate_motion"][..],
            "motion",
        ),
        (
            "structural",
            "Choose material, supports and loads. Check stress and deflection.",
            &["suggest_material", "simulate_load", "find_weak_points"],
            "structural",
        ),
        (
            "visual",
            "Inspect visible features and trace suspect pixels or reference differences to parts.",
            &["visual_review", "inspect_views"],
            "review",
        ),
        (
            "printing",
            "Check wall thickness, overhangs and print orientation.",
            &["manufacture", "print"],
            "manufacturing",
        ),
    ] {
        if has(id) {
            add(id, &[previous], goal, tools, Some(role));
            checks.push(id);
        }
    }
    if checks.is_empty() {
        checks.push(previous);
    }
    add("review", &checks, "Verify each acceptance criterion. Correct failures and repeat affected checks before delivery.",
        &["verify_requirements","review_design"], Some("review"));
    let delivery = if has("rendering") {
        "Check framing, background and lighting. Deliver the render, model and editable source."
    } else {
        "Inspect the preview, then deliver the model and editable source."
    };
    add(
        "deliver",
        &["review"],
        delivery,
        &["preview", "export"],
        None,
    );
    let workflow = workflow::plan(s, req.brief, req.requirements, domains, req.inputs)?;
    Ok(
        json!({"brief":workflow.brief, "requirements":workflow.requirements, "domains":workflow.domains,
        "inferredDomains":inferred,"source":source,"steps":steps,
        "missingInputs":workflow.missing_inputs(s),"manualReview":workflow.manual_review(),"workflow":workflow}),
    )
}
