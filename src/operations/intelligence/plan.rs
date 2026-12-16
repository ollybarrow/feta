use super::{text, Fault, Session};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const DOMAINS: &[&str] = &[
    "cad",
    "assembly",
    "electronics",
    "wiring",
    "motion",
    "structural",
    "printing",
    "rendering",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    brief: String,
    #[serde(default)]
    requirements: Vec<String>,
    domains: Option<Vec<String>>,
}

// Select relevant tasks. A number in the brief never becomes an assumed
// engineering limit. The caller retains all criteria for review.
fn infer(req: &Request) -> Vec<String> {
    let terms = std::iter::once(&req.brief)
        .chain(&req.requirements)
        .flat_map(|s| s.split(|c: char| !c.is_alphanumeric()))
        .map(str::to_lowercase)
        .collect::<std::collections::BTreeSet<_>>();
    let has = |words: &str| words.split_whitespace().any(|word| terms.contains(word));
    let wiring = has("wire wires wiring harness connector connectors cable cables");
    let printing = has("print prints printing printable printed fdm stl 3mf");
    let motion = has("slide slider sliding motion hinge hinged joint animate moving");
    let structural = has("load loads stress deflection strength strain withstand kg newtons");
    let cad = has("cad step iges parametric sketch millimetres");
    let assembly = has("assembly assemble fit mates fitment tolerance");
    [
        ("cad", printing || structural || cad),
        ("assembly", motion || wiring || assembly),
        (
            "electronics",
            has("pcb kicad circuit electronics electronic led"),
        ),
        ("wiring", wiring),
        ("motion", motion),
        ("structural", structural),
        ("printing", printing),
        (
            "rendering",
            has("render rendering renders 4k transparent photoreal photo"),
        ),
    ]
    .into_iter()
    .filter(|(_, active)| *active)
    .map(|(name, _)| name.to_owned())
    .collect()
}

pub(super) fn run(s: &Session, args: Value) -> Result<Value, Fault> {
    let mut req: Request = serde_json::from_value(args)?;
    text(&req.brief, "brief", 4096)?;
    if req.requirements.len() > 32 {
        return Err("provide at most 32 acceptance criteria".into());
    }
    for criterion in &req.requirements {
        text(criterion, "requirement", 512)?;
    }
    let inferred = req.domains.is_none();
    let domains = req.domains.take().unwrap_or_else(|| infer(&req));
    for (i, domain) in domains.iter().enumerate() {
        if !DOMAINS.contains(&domain.as_str()) || domains[..i].contains(domain) {
            return Err(format!("unknown or duplicated domain {domain:?}").into());
        }
    }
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
            "Create or edit the required parts in metres and verify their extents.",
            &["put", "edit", "inspect_geometry"],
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
            "assembly",
            "Resolve mates and verify clearances with tolerances.",
            &["assembly", "validate_tolerances", "detect_interference"],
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
    Ok(
        json!({"brief":req.brief,"requirements":req.requirements,"domains":domains,
        "inferredDomains":inferred,"source":source,"steps":steps}),
    )
}
