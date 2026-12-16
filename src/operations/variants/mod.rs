//! Compare immutable, independently rebuilt scenes against fixed requirements.
mod measure;
mod rank;
mod schema;

use super::Fault;
use crate::{
    manufacture,
    model::{valid_name, Scene},
    project::Group,
    session::Session,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) use schema::descriptors;

type Values = BTreeMap<String, f64>;
const MAX_VARIANTS: usize = 64;
const MAX_CHECKS: usize = 32;
const MAX_OBJECTIVES: usize = 8;

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Metric {
    SpanXMm,
    SpanYMm,
    SpanZMm,
    AreaMm2,
    VolumeMm3,
    MassG,
    Cost,
    Parts,
    Triangles,
    ClearanceMm,
    InterferencePairs,
    SafetyFactor,
    MaxDeflectionMm,
    PeakStressMpa,
    BeamMassG,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Min,
    Max,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Criterion {
    metric: Metric,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    other: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    direction: Option<Direction>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Screen {
    wall_mm: f64,
    overhang_deg: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    name: String,
    scene: Option<Scene>,
    overrides: Option<Values>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Request {
    requirements: Vec<Criterion>,
    objectives: Vec<Criterion>,
    manufacture: Option<Screen>,
    load_case: Option<Value>,
    density_gcm3: Option<f64>,
    cost_per_kg: Option<f64>,
    plan: Option<Value>,
    groups: BTreeMap<String, Group>,
    variables: BTreeMap<String, Vec<f64>>,
    variants: Vec<Variant>,
    include_scene: bool,
}

impl Request {
    fn validate(&self) -> Result<(), Fault> {
        if self.requirements.len() > MAX_CHECKS || self.objectives.len() > MAX_OBJECTIVES {
            return Err("expected up to 32 requirements and 8 ordered objectives".into());
        }
        if let Some(m) = &self.manufacture {
            manufacture::validate_limits(m.wall_mm, m.overhang_deg)?;
        }
        if self.density_gcm3.is_some_and(|d| d <= 0.) || self.cost_per_kg.is_some_and(|v| v < 0.) {
            return Err("densityGcm3 must be positive and costPerKg nonnegative".into());
        }
        if let Some(case) = &self.load_case {
            let obj = case
                .as_object()
                .ok_or("loadCase requires a simulate_load object")?;
            if obj.values().any(Value::is_null)
                || ["ifRevision", "materials", "objective"]
                    .iter()
                    .any(|k| obj.contains_key(*k))
            {
                return Err("use simulate_load arguments inside loadCase and set ifRevision on the outer request".into());
            }
        }
        for (criteria, objective) in [(&self.requirements, false), (&self.objectives, true)] {
            let mut labels = BTreeSet::new();
            for c in criteria {
                if c.label
                    .iter()
                    .chain(&c.part)
                    .chain(&c.other)
                    .any(|s| !valid_name(s))
                {
                    return Err("invalid label or part name".into());
                }
                if let Some(label) = &c.label {
                    if !labels.insert(label.to_lowercase()) {
                        return Err(format!("duplicate label {label:?}").into());
                    }
                }
                if objective != c.direction.is_some()
                    || objective == (c.min.is_some() || c.max.is_some())
                {
                    return Err(
                        "requirements need min or max, objectives need direction min or max".into(),
                    );
                }
                if c.min.iter().chain(&c.max).any(|&v| v < 0.)
                    || c.min.zip(c.max).is_some_and(|(a, b)| a > b)
                {
                    return Err("requirement bounds must be nonnegative with min <= max".into());
                }
                if c.metric == Metric::ClearanceMm {
                    if c.part.is_none() || c.other.is_none() || c.part == c.other {
                        return Err("clearance_mm needs distinct part and other names".into());
                    }
                } else if c.other.is_some() {
                    return Err("only clearance_mm accepts other".into());
                }
                if c.part.is_some() && matches!(c.metric, Metric::Parts | Metric::InterferencePairs)
                {
                    return Err("parts and interference_pairs measure the whole scene".into());
                }
                if matches!(
                    c.metric,
                    Metric::SafetyFactor
                        | Metric::MaxDeflectionMm
                        | Metric::PeakStressMpa
                        | Metric::BeamMassG
                ) && (self.load_case.is_none() || c.part.is_some())
                {
                    return Err(
                        "beam metrics require a loadCase. Set part inside loadCase only".into(),
                    );
                }
                if matches!(c.metric, Metric::MassG | Metric::Cost) && self.density_gcm3.is_none() {
                    return Err("supply densityGcm3 for mass_g and cost".into());
                }
                if c.metric == Metric::Cost && self.cost_per_kg.is_none() {
                    return Err("supply costPerKg for cost".into());
                }
            }
        }
        Ok(())
    }
}

// Serde also accepts positional arrays for named structs. Require the same
// object shapes the tools advertise, even on the schema-free JSON transport.
fn parse(args: Value) -> Result<Request, Fault> {
    for key in ["requirements", "objectives", "variants"] {
        if let Some(Value::Array(items)) = args.get(key) {
            for item in items {
                let obj = item
                    .as_object()
                    .ok_or_else(|| format!("{key} entries must be objects"))?;
                if obj.values().any(Value::is_null)
                    || ["metric", "direction"]
                        .iter()
                        .any(|k| obj.get(*k).is_some_and(|v| !v.is_string()))
                    || obj.get("scene").is_some_and(|s| !s.is_object())
                {
                    return Err(format!("invalid {key} entry").into());
                }
            }
        }
    }
    if ["plan", "manufacture"]
        .iter()
        .any(|key| args.get(*key).is_some_and(|v| !v.is_object()))
        || args["groups"]
            .as_object()
            .is_some_and(|map| map.values().any(|v| !v.is_object()))
    {
        return Err("expected objects for plan, manufacture and each group".into());
    }
    let req: Request = serde_json::from_value(args)?;
    req.validate()?;
    Ok(req)
}

// One immutable test specification governs every trial, including the
// independent replay of a winning design.
pub(super) struct Assessment(Request);

impl Assessment {
    pub(super) fn new(args: Value) -> Result<Self, Fault> {
        parse(args).map(Self)
    }

    pub(super) fn measure(&self, s: &Session, review: bool) -> Result<(Value, Vec<f64>), Fault> {
        let result = measure::evaluate(s, &self.0, review)?;
        Ok((result.report, result.scores))
    }
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    let mut req = parse(args)?;
    match op {
        "compare_variants" | "optimise_design" => rank::run(s, req, op == "optimise_design"),
        "verify_requirements" | "review_design" => {
            let review = op == "review_design";
            if review && req.manufacture.is_none() {
                req.manufacture = Some(Screen {
                    wall_mm: 0.8,
                    overhang_deg: 45.,
                });
            }
            if req.requirements.is_empty() && req.manufacture.is_none() && req.load_case.is_none() {
                return Err("provide requirements, loadCase or a manufacture screen".into());
            }
            let evidence = measure::evaluate(s, &req, review)?;
            Ok(evidence.report)
        }
        _ => Err("unknown variant tool".into()),
    }
}
