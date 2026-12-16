//! Fixed engineering requirements evaluated on the selected Open CASCADE bodies.
use crate::model::valid_name;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    label: String,
    part: String,
    metric: Metric,
    min: Option<f64>,
    max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    density_g_cm3: Option<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Metric {
    SpanXMm,
    SpanYMm,
    SpanZMm,
    VolumeMm3,
    AreaMm2,
    Solids,
    MassG,
}

pub(super) fn validate(checks: &[Check]) -> Result<(), String> {
    let mut labels = BTreeSet::new();
    for check in checks {
        let label = &check.label;
        if !valid_name(label) || !valid_name(&check.part) {
            return Err(format!(
                "check {label:?} requires a valid label and part name"
            ));
        }
        if !labels.insert(label.to_lowercase()) {
            return Err(format!("duplicate check label {label:?}"));
        }
        let bounds = [check.min, check.max];
        if bounds == [None, None]
            || bounds
                .into_iter()
                .flatten()
                .any(|x| !x.is_finite() || x < 0.)
            || check.min.zip(check.max).is_some_and(|(lo, hi)| lo > hi)
        {
            return Err(format!(
                "check {label:?} needs finite nonnegative min or max with min <= max"
            ));
        }
        match (check.metric, check.density_g_cm3) {
            (Metric::MassG, Some(d)) if d.is_finite() && d > 0. => (),
            (Metric::MassG, _) => {
                return Err(format!(
                    "check {label:?} needs positive finite density_g_cm3"
                ))
            }
            (_, Some(_)) => {
                return Err(format!(
                    "check {label:?} accepts density_g_cm3 only for mass_g"
                ))
            }
            (_, None) => (),
        }
    }
    Ok(())
}

pub(super) fn validate_outputs(checks: &[Check], outputs: &Value) -> Result<(), String> {
    let outputs = outputs.as_array().ok_or("missing CAD outputs")?;
    for check in checks {
        if !outputs.iter().any(|id| id == &check.part) {
            return Err(format!(
                "check {:?} requires {:?} to be a selected CAD output",
                check.label, check.part
            ));
        }
    }
    Ok(())
}

impl Check {
    fn measure(&self, part: &Value) -> Option<f64> {
        let span = |axis: usize| -> Option<f64> {
            let bounds = &part["bounds_mm"];
            Some(bounds[1][axis].as_f64()? - bounds[0][axis].as_f64()?)
        };
        let value = match self.metric {
            Metric::SpanXMm => span(0)?,
            Metric::SpanYMm => span(1)?,
            Metric::SpanZMm => span(2)?,
            Metric::VolumeMm3 => part["volume_mm3"].as_f64()?,
            Metric::AreaMm2 => part["area_mm2"].as_f64()?,
            Metric::Solids => part["solids"].as_u64()? as f64,
            Metric::MassG => part["volume_mm3"].as_f64()? / 1000. * self.density_g_cm3?,
        };
        (value.is_finite() && value > 0.).then_some(value)
    }

    fn result(&self, actual: f64) -> Value {
        // Compare with the violated bound, never normalize by the candidate.
        // Limit extreme ratios so the sum stays finite across many checks.
        let (bound, reason) = match (self.min, self.max) {
            (Some(min), _) if actual < min => (min, "below_min"),
            (_, Some(max)) if actual > max => (max, "above_max"),
            _ => (actual, ""),
        };
        let ratio = (actual - bound).abs() / bound.max(1.);
        let pass = ratio == 0. || (self.metric != Metric::Solids && ratio <= 1e-9);
        let mut row = json!(self);
        row["actual"] = json!(actual);
        row["pass"] = json!(pass);
        row["penalty"] = json!(if pass { 0. } else { ratio.min(1e12) });
        if !pass {
            row["violation"] = json!(reason);
        }
        row
    }
}

pub(super) fn evaluate(checks: &[Check], parts: &Value) -> Result<Vec<Value>, String> {
    let mut by_name = BTreeMap::new();
    for part in parts.as_array().ok_or("missing CAD part measurements")? {
        let name = part["name"].as_str().ok_or("missing CAD part name")?;
        if by_name.insert(name, part).is_some() {
            return Err(format!("duplicate CAD measurements for {name:?}"));
        }
    }
    checks
        .iter()
        .map(|check| {
            let actual = by_name
                .get(check.part.as_str())
                .and_then(|part| check.measure(part))
                .ok_or_else(|| {
                    format!(
                        "check {:?} has missing or invalid CAD measurements for {:?}",
                        check.label, check.part
                    )
                })?;
            Ok(check.result(actual))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(metric: &str) -> Value {
        json!({"label": metric, "part":"panel", "metric": metric, "min":1})
    }

    fn parse(raw: Value) -> Result<Vec<Check>, String> {
        let checks: Vec<Check> = serde_json::from_value(raw).map_err(|e| e.to_string())?;
        validate(&checks)?;
        Ok(checks)
    }

    #[test]
    fn selected_body_metrics_and_mass_conversion() {
        let mut mass = check("mass_g");
        mass["density_g_cm3"] = json!(2.7);
        let goals = parse(json!([
            check("span_x_mm"),
            check("span_y_mm"),
            check("span_z_mm"),
            check("volume_mm3"),
            check("area_mm2"),
            check("solids"),
            mass
        ]))
        .unwrap();
        let parts = json!([
            {"name":"other","solids":8},
            {"name":"panel","bounds_mm":[[-3,2,0],[7,6,50]],"volume_mm3":2000,"area_mm2":1480,"solids":1}
        ]);
        validate_outputs(&goals, &json!(["other", "panel"])).unwrap();
        assert!(validate_outputs(&goals, &json!(["other"])).is_err());
        let rows = evaluate(&goals, &parts).unwrap();
        for (row, value) in rows.iter().zip([10., 4., 50., 2000., 1480., 1., 5.4]) {
            assert_eq!(row["actual"], value);
            assert_eq!(row["pass"], true);
            assert_eq!(row["penalty"], 0.);
            assert!(row["max"].is_null());
        }
        assert_eq!(rows[6]["density_g_cm3"], 2.7);
        assert!(evaluate(&goals, &json!([])).is_err());
        assert!(evaluate(&goals, &json!([{"name":"panel"}])).is_err());
    }

    #[test]
    fn fixed_scale_and_roundoff_at_boundaries() {
        let goals =
            parse(json!([{"label":"size","part":"panel","metric":"area_mm2","min":10,"max":20}]))
                .unwrap();
        let result = |a| goals[0].result(a);
        assert_eq!(result(8.)["violation"], "below_min");
        assert_eq!(result(8.)["penalty"], 0.2);
        assert_eq!(result(10. - 1e-10)["pass"], true);
        assert_eq!(result(20. + 1e-10)["pass"], true);
        assert_eq!(result(25.)["violation"], "above_max");
        assert_eq!(result(25.)["penalty"], 0.25);
        assert!(result(f64::MAX)["penalty"].as_f64().unwrap().is_finite());
    }

    #[test]
    fn rejects_ambiguous_bounds_or_density() {
        let count = check("solids");
        for raw in [
            json!([count, count]),
            json!([check("mass_g")]),
            json!([check("missing")]),
        ] {
            assert!(parse(raw).is_err());
        }
        for (key, value) in [
            ("min", Value::Null),
            ("min", json!(-1)),
            ("max", json!(0)),
            ("density_g_cm3", json!(2)),
            ("part", json!("")),
            ("unknown", json!(1)),
        ] {
            let mut c = count.clone();
            c[key] = value;
            assert!(parse(json!([c])).is_err());
        }
        let mut c = check("mass_g");
        c["density_g_cm3"] = json!(0);
        assert!(parse(json!([c])).is_err());
    }
}
