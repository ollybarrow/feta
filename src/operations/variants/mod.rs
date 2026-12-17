//! Compare immutable, independently rebuilt scenes against fixed requirements.
mod candidates;
mod measure;
mod rank;
mod schema;
mod validation;

use super::Fault;
use crate::{model::Scene, project::Group, session::Session};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use validation::parse;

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
