use super::{Fault, Metric, Request, Value, MAX_CHECKS, MAX_OBJECTIVES};
use crate::{manufacture, model::valid_name};
use std::collections::BTreeSet;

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
pub(super) fn parse(args: Value) -> Result<Request, Fault> {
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
