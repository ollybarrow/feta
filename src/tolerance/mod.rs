//! Directed, worst-case tolerance analysis in millimetres. Read from a
//! compensated copy of the scene, and keep actual geometry separate from
//! expected post-process sizes.
mod checks;
mod geometry;
#[cfg(test)]
mod tests;

use crate::{
    model::{valid_name, Scene},
    session::Session,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    dimensions: BTreeMap<String, Dimension>,
    #[serde(default)]
    fits: Vec<checks::Fit>,
    #[serde(default)]
    stacks: Vec<checks::Stack>,
    #[serde(default)]
    adjustments: Vec<Adjustment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adjustment {
    part: String,
    #[serde(default)]
    shrink_percent: f64,
    #[serde(default)]
    bore_allowance_mm: f64,
    #[serde(default)]
    shaft_allowance_mm: f64,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Feature {
    X,
    Y,
    Z,
    Bore,
    FacetedBore,
    Shaft,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dimension {
    part: Option<String>,
    feature: Option<Feature>,
    nominal_mm: Option<f64>,
    tolerance_mm: Option<f64>,
    minus_mm: Option<f64>,
    plus_mm: Option<f64>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct Interval {
    nominal_mm: f64,
    min_mm: f64,
    max_mm: f64,
}

impl Dimension {
    fn read(&self, model: &geometry::Model) -> Result<(Interval, Value), String> {
        let (source, geometry, nominal) = match (&self.part, self.feature, self.nominal_mm) {
            (Some(name), Some(feature), None) => model.read(name, feature)?,
            (None, None, Some(x)) => (x, x, x),
            _ => return Err("supply either nominal_mm or part and feature".into()),
        };
        if self.tolerance_mm.is_some() && (self.minus_mm.is_some() || self.plus_mm.is_some()) {
            return Err("choose tolerance_mm or separate minus_mm and plus_mm".into());
        }
        let minus = self.tolerance_mm.or(self.minus_mm).unwrap_or(0.);
        let plus = self.tolerance_mm.or(self.plus_mm).unwrap_or(0.);
        if nominal <= 0. || minus < 0. || plus < 0. || minus >= nominal || nominal + plus > 1e13 {
            return Err(
                "tolerances must be nonnegative and the size range inside (0, 10^13] mm".into(),
            );
        }
        let size = Interval {
            nominal_mm: nominal,
            min_mm: nominal - minus,
            max_mm: nominal + plus,
        };
        let record = json!({"part":self.part,"feature":self.feature,"source_mm":source,
            "geometry_mm":geometry,"nominal_mm":nominal,"minus_mm":minus,"plus_mm":plus,
            "min_mm":size.min_mm,"max_mm":size.max_mm});
        Ok((size, record))
    }
}

pub fn solve(base: &Session, plan: &Value) -> Result<(Scene, Value), String> {
    let plan = Plan::deserialize(plan).map_err(|e| format!("tolerance plan: {e}"))?;
    if plan.version != 1 {
        return Err("expected tolerance plan version 1".into());
    }
    if !(1..=512).contains(&plan.dimensions.len())
        || plan.adjustments.len() > 512
        || plan.fits.len() + plan.stacks.len() > 512
    {
        return Err(
            "use 1..512 dimensions, up to 512 part adjustments and up to 512 checks".into(),
        );
    }
    let model = geometry::Model::prepare(base, &plan.adjustments)?;
    let mut dimensions = BTreeMap::new();
    let mut sizes = BTreeMap::new();
    for (key, dim) in &plan.dimensions {
        if !valid_name(key) {
            return Err(format!("invalid dimension name {key:?}"));
        }
        let (size, report) = dim
            .read(&model)
            .map_err(|e| format!("dimension {key:?}: {e}"))?;
        dimensions.insert(key, report);
        sizes.insert(key.as_str(), size);
    }
    let mut names = BTreeSet::new();
    let mut warnings = vec![];
    let mut results = vec![];
    let mut record = |name: &str, mut result: Value| -> Result<(), String> {
        if !valid_name(name) || !names.insert(name.to_owned()) {
            return Err(format!("invalid or repeated check name {name:?}"));
        }
        result["name"] = json!(name);
        for issue in result["issues"].as_array().unwrap() {
            warnings.push(format!("{name}: {}", issue.as_str().unwrap()));
        }
        results.push(result);
        Ok(())
    };
    for fit in &plan.fits {
        record(
            &fit.name,
            fit.check(&sizes)
                .map_err(|e| format!("fit {:?}: {e}", fit.name))?,
        )?;
    }
    for stack in &plan.stacks {
        record(
            &stack.name,
            stack
                .check(&sizes)
                .map_err(|e| format!("stack {:?}: {e}", stack.name))?,
        )?;
    }
    let (fits, stacks) = results.split_at(plan.fits.len());
    let report = json!({"pass":warnings.is_empty(),"warnings":warnings,"dimensions":dimensions,
        "fits":fits,"stacks":stacks,"results":results,"adjustments":model.edits});
    Ok((model.scene, report))
}

pub fn csv(report: &Value) -> String {
    let mut out = String::from(concat!(
        "Category,Name,Type,Nominal (mm),Minimum (mm),Maximum (mm),Source (mm),Geometry (mm),",
        "Part,Actual,Lower limit (mm),Upper limit (mm),Suggested drill (mm),Pass,Issues\r\n"
    ));
    let mut row = |category: &str, name: &str, value: &Value| {
        let numeric = |field: &str| {
            value[field]
                .as_f64()
                .map(|v| {
                    format!("{v:.9}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                })
                .unwrap_or_default()
        };
        let issue = value["issues"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .unwrap_or_default();
        let kind = value["kind"]
            .as_str()
            .or_else(|| value["feature"].as_str())
            .unwrap_or("literal");
        let safe = |label: &str| {
            let prefix = if label.trim_start().starts_with(['=', '+', '-', '@']) {
                "'"
            } else {
                ""
            };
            format!("\"{prefix}{}\"", label.replace('"', "\"\""))
        };
        out.push_str(
            &[
                category.into(),
                safe(name),
                kind.into(),
                numeric("nominal_mm"),
                numeric("min_mm"),
                numeric("max_mm"),
                numeric("source_mm"),
                numeric("geometry_mm"),
                safe(value["part"].as_str().unwrap_or_default()),
                safe(value["actual"].as_str().unwrap_or_default()),
                numeric(if category == "fit" {
                    "min_clearance_mm"
                } else {
                    "lower_limit_mm"
                }),
                numeric(if category == "fit" {
                    "max_clearance_mm"
                } else {
                    "upper_limit_mm"
                }),
                numeric("suggested_drill_mm"),
                value["pass"]
                    .as_bool()
                    .map(|b| b.to_string())
                    .unwrap_or_default(),
                safe(&issue),
            ]
            .join(","),
        );
        out.push_str("\r\n");
    };
    if let Some(map) = report["dimensions"].as_object() {
        for (name, d) in map {
            row("dimension", name, d)
        }
    }
    if let Some(checks) = report["results"].as_array() {
        for check in checks {
            let category = if check["kind"] == "stack" {
                "stack"
            } else {
                "fit"
            };
            row(category, check["name"].as_str().unwrap_or_default(), check);
        }
    }
    out
}
