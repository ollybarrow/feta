use super::{files, paint::matches, Frame, Measure, Paint};
use feta::{audit::Plan, inspect::PartBounds, model::Mesh, session::Session};
use serde_json::Value;
use std::collections::HashMap;

fn numbers(data: &Value) -> Vec<f64> {
    data.as_array()
        .map(|values| values.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_else(|| data.as_f64().into_iter().collect())
}

fn display(values: &[f64]) -> String {
    if values.is_empty() {
        return "missing".into();
    }
    let items = values.iter().map(|n| {
        if n.abs() < 1e-6 && *n != 0.0 {
            return format!("{n:.2e}");
        }
        format!("{n:.6}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    });
    items.collect::<Vec<_>>().join(", ")
}

// Measurements for each sorted part have the same index as its name.
// Aggregate checks (e.g. span) have no individual culprit, so mark the group.
fn affected(row: &Value, selector: &str, actual: &[f64], targets: &[f64]) -> Vec<String> {
    let names = row["names"].as_array().map_or(&[][..], Vec::as_slice);
    let mut failures = vec![];
    if names.len() == actual.len() && actual.len() == targets.len() {
        let tolerance = row["tolerance"].as_f64().unwrap_or_default();
        for ((name, a), t) in names.iter().zip(actual).zip(targets) {
            if (a - t).abs() > tolerance {
                if let Some(name) = name.as_str() {
                    failures.push(name.to_owned());
                }
            }
        }
    }
    if failures.is_empty() {
        failures.push(selector.to_owned());
    }
    failures
}

fn bounds(mesh: &Mesh) -> PartBounds {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for &index in &mesh.indices {
        let point = mesh.positions[index as usize];
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    PartBounds {
        name: mesh.name.clone(),
        min,
        max,
    }
}

impl Frame {
    pub(super) fn read_issues(&mut self, data: &Value) {
        self.issues.extend(
            data["issues"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(data.get("error"))
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
    }

    pub(super) fn read_audit(&mut self, audit: &Value) {
        self.read_issues(audit);
        for row in audit["results"].as_array().into_iter().flatten() {
            let (Some(label), Some(parts), Some(pass)) = (
                row["label"].as_str(),
                row["parts"].as_str(),
                row["pass"].as_bool(),
            ) else {
                continue;
            };
            let actual = numbers(&row["actual"]);
            let target = numbers(&row["target"]);
            if !pass {
                self.defects.extend(affected(row, parts, &actual, &target));
            }
            let unit = if row["metric"] == "count" { "" } else { " m" };
            let tolerance = row["tolerance"]
                .as_f64()
                .filter(|n| *n > 0.)
                .map(|n| format!(" ± {}", display(&[n])))
                .unwrap_or_default();
            let value = format!(
                "{}{} · target {}{}{}",
                display(&actual),
                if actual.is_empty() { "" } else { unit },
                display(&target),
                tolerance,
                unit
            );
            self.measures.push(Measure {
                label: label.to_owned(),
                value,
                pass,
                selector: parts.to_owned(),
            });
        }
    }

    fn compare_repair(&mut self) {
        let (Some(original), Some(repair)) = (&self.scene, &self.repair) else {
            return;
        };
        let (Ok(old), Ok(new)) = (original.read(), repair.read()) else {
            return;
        };
        let parts: HashMap<_, _> = new.parts.iter().map(|p| (p.name.as_str(), p)).collect();
        self.repaired = old
            .parts
            .into_iter()
            .filter(|p| parts.get(p.name.as_str()).copied() != Some(p))
            .map(|p| p.name)
            .collect();
        self.repair_count = self.repaired.len();
    }

    /// Run only when a frame is opened. Never fail a partial
    /// assembly for missing jobs or measure its incomplete overall envelope.
    pub fn inspect(&mut self) -> Result<(), String> {
        self.compare_repair();
        if let Some(Ok(scene)) = self.scene.as_ref().map(|file| file.read()) {
            self.name = scene.name;
        }
        let Some(path) = &self.plan else {
            return Ok(());
        };
        let mut spec: Value =
            serde_json::from_slice(&files::bytes(path, 65536)?).map_err(|e| e.to_string())?;
        let mut scene = self.scene(Paint::Original)?;
        if self.components.len() < self.owners.len() {
            let checks = spec["checks"]
                .as_array_mut()
                .ok_or("Missing measurement checks")?;
            checks.retain(|check| {
                let Some(parts) = check["parts"].as_str() else {
                    return false;
                };
                if parts == "*" || !scene.parts.iter().any(|p| matches(parts, &p.name)) {
                    return false;
                }
                // Other workers can add members to a wildcard group. Only
                // test constraints that apply independently to each member.
                !parts.contains('*')
                    || check["target"].is_number()
                        && matches!(
                            check["metric"].as_str(),
                            Some("size" | "min" | "max" | "center")
                        )
            });
            if checks.is_empty() {
                self.plan = None;
                return Ok(());
            }
        }
        let plan: Plan = serde_json::from_value(spec).map_err(|e| e.to_string())?;
        // Work on source triangles without baking surface textures. Frozen
        // rounds use their actual post-export measurements from audit.json.
        for part in &mut scene.parts {
            part.material = None;
        }
        let mut session = Session::default();
        session.load(scene)?;
        let parts: Vec<_> = session.meshes().into_iter().map(bounds).collect();
        let mut report = plan.evaluate(&parts);
        for issue in &mut report.issues {
            *issue = issue.replacen("GLB measurement", "Preview measurement", 1);
        }
        self.read_audit(&serde_json::to_value(report).map_err(|e| e.to_string())?);
        self.plan = None;
        Ok(())
    }
}
