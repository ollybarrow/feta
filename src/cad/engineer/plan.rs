//! Parse and validate the fixed bounds and acceptance checks before searching.
use super::{checks, search::Range, Fault};
use crate::{cad::check_tolerance, manufacture};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manufacturing {
    pub(super) wall_mm: f64,
    pub(super) overhang_deg: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub(super) variables: BTreeMap<String, Range>,
    #[serde(default = "default_attempts")]
    pub(super) max_attempts: usize,
    #[serde(default = "default_tolerance")]
    pub(super) tolerance_mm: f64,
    #[serde(default)]
    pub(super) checks: Vec<checks::Check>,
    pub(super) manufacture: Option<Manufacturing>,
    pub(super) motion: Option<Value>,
}

fn default_attempts() -> usize {
    12
}
fn default_tolerance() -> f64 {
    crate::reverse::DEFAULT_MM
}

impl Plan {
    pub(super) fn parse(raw: &Value) -> Result<Self, Fault> {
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
