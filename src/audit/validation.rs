use super::{Check, Metric, Plan, Target};
use crate::{model::valid_name, session::MAX_PARTS};
use std::collections::BTreeMap;

impl Check {
    // Each metric contributes a lower and upper bound on the same selector's population.
    fn cardinality(&self) -> (usize, usize) {
        match &self.target {
            Target::Each(values) => (values.len(), values.len()),
            Target::One(n) if self.metric == Metric::Count => (*n as usize, *n as usize),
            Target::One(n) if self.metric == Metric::CenterSpan && *n > 0. => (2, MAX_PARTS),
            Target::One(_) => (1, MAX_PARTS),
        }
    }
}

fn selector_limit(parts: &str) -> Result<usize, String> {
    let literal = parts.trim_matches('*');
    let mut name = literal.to_owned();
    // Whitespace at a wildcard boundary can be internal to a valid name.
    if name.is_empty() || name.starts_with(char::is_whitespace) {
        name.insert(0, '_');
    }
    if name.ends_with(char::is_whitespace) {
        name.push('_');
    }
    if !valid_name(&name) {
        return Err(format!(
            "selector {parts:?} cannot match a native part name"
        ));
    }
    if !parts.contains('*') || (name == literal && !valid_name(&format!("{name}_"))) {
        return Ok(1);
    }
    Ok(MAX_PARTS)
}

impl Plan {
    /// Studio builds one native scene with unique names. Standalone GLBs can repeat names.
    pub fn validate_native(&self) -> Result<(), String> {
        let mut ranges = BTreeMap::from([("*", (1, MAX_PARTS))]);
        for check in &self.checks {
            let parts = check.parts.as_str();
            let (lo, hi) = check.cardinality();
            let (min, max) = ranges.entry(parts).or_insert((1, selector_limit(parts)?));
            *min = lo.max(*min);
            *max = hi.min(*max);
            if *min > *max {
                return Err(format!(
                    "check {:?} on {parts:?} requires at least {min} parts but allows at most {max}. Native names are unique. Use a prefix ending in * for groups and consistent counts and target lists.",
                    check.label
                ));
            }
        }
        // Exact names and prefixes form a tree. Sum disjoint children before visiting
        // their parent. Suffix and substring matches can overlap any branch.
        let mut groups: Vec<_> = ranges
            .keys()
            .copied()
            .filter(|s| !s.starts_with('*') || *s == "*")
            .collect();
        groups.sort_by_key(|s| (s.trim_end_matches('*').len(), !s.ends_with('*')));
        let mut children = BTreeMap::new();
        while let Some(parts) = groups.pop() {
            let (lo, hi) = ranges[parts];
            let required = lo.max(*children.get(parts).unwrap_or(&0));
            if required > hi {
                return Err(format!(
                    "groups under {parts:?} need at least {required} distinct native parts but allow only {hi}"
                ));
            }
            if let Some(parent) = groups.iter().rev().find(|s| {
                s.strip_suffix('*')
                    .is_some_and(|prefix| parts.starts_with(prefix))
            }) {
                *children.entry(*parent).or_insert(0) += required;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn check(parts: &str, metric: &str, target: Value) -> Value {
        json!({"parts":parts,"metric":metric,"axis":"x","target":target,"tolerance":0,"basis":"design"})
    }

    fn spec(mut checks: Vec<Value>) -> Value {
        for (index, check) in checks.iter_mut().enumerate() {
            check["label"] = json!(format!("check {index}"));
        }
        json!({"frame":"Y up","checks":checks})
    }

    fn count(parts: &str, n: usize) -> Value {
        check(parts, "count", json!(n))
    }

    #[test]
    fn direct_deserialization_also_validates_the_plan() {
        let mut missing_axis = check("foot", "min", json!(0));
        missing_axis.as_object_mut().unwrap().remove("axis");
        for invalid in [
            spec(vec![]),
            spec(vec![missing_axis]),
            spec(vec![count("foot", 0)]),
        ] {
            assert!(serde_json::from_value::<Plan>(invalid).is_err());
        }
        let valid = spec(vec![count("foot", 1)]);
        let plan = serde_json::from_value::<Plan>(valid).unwrap();
        Plan::parse(&serde_json::to_string(&plan).unwrap()).unwrap();
    }

    #[test]
    fn native_validation_rejects_impossible_names_and_cardinalities_only_for_studio() {
        for checks in [
            vec![count("foot", 2)],
            vec![count("*", MAX_PARTS + 1)],
            vec![count("foot\nleft*", 1)],
            vec![count(&"é".repeat(65), 1)],
            vec![
                count("foot.*", 4),
                check("foot.*", "center", json!([-1, 1])),
            ],
            vec![
                check("foot.*", "size", json!([1, 1])),
                check("foot.*", "min", json!([0])),
            ],
            vec![check("foot", "center_span", json!(3))],
            vec![count("foot.*", 3), count("foot.a*", 2), count("foot.b*", 2)],
            vec![count("foot.*", MAX_PARTS), count("body", 1)],
        ] {
            let text = spec(checks).to_string();
            let plan = Plan::parse(&text).unwrap();
            assert!(plan.validate_native().is_err(), "{text}");
        }
    }

    #[test]
    fn overlapping_selectors_do_not_double_count_native_parts() {
        let text = spec(vec![
            count("*", 4),
            count("foot.*", 4),
            count("foot.front.*", 2),
            count("foot.front.left", 1),
            count("foot.front.right", 1),
            count("foot.rear.*", 2),
            count("*left", 2),
            count("*foot*", 4),
            check("foot.*", "center", json!([-1, -1, 1, 1])),
            check("foot.*", "min", json!(0)),
        ])
        .to_string();
        Plan::parse(&text).unwrap().validate_native().unwrap();
    }
}
