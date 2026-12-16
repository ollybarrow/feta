//! Deterministic grid search. Rank feasible variants lexicographically and
//! report the entire nondominated set so agents can inspect tradeoffs.
use super::{
    measure, valid_name, Criterion, Direction, Fault, Request, Session, Values, Variant,
    MAX_VARIANTS,
};
use crate::{
    params,
    project::{self, Snapshot},
};
use serde_json::{json, Value};
use std::{cmp::Ordering, collections::BTreeSet};

fn grid(req: &Request) -> Result<Vec<Variant>, Fault> {
    if !(1..=8).contains(&req.variables.len()) {
        return Err("supply 1 to 8 variables as arrays of numeric settings".into());
    }
    let mut rows = vec![Values::new()];
    for (name, values) in &req.variables {
        if values.is_empty() || values.len() > MAX_VARIANTS / rows.len() {
            return Err("supply 2 to 64 combinations in the variable grid".into());
        }
        for (i, v) in values.iter().enumerate() {
            if values[..i].contains(v) {
                return Err(format!("duplicate setting for variable {name:?}").into());
            }
        }
        let mut next = Vec::new();
        for row in rows {
            for v in values {
                let mut settings = row.clone();
                settings.insert(name.clone(), *v);
                next.push(settings);
            }
        }
        rows = next;
    }
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(index, overrides)| Variant {
            name: format!("variant-{}", index + 1),
            overrides: Some(overrides),
            scene: None,
        })
        .collect())
}

fn candidates(req: &mut Request, optimise: bool) -> Result<Vec<Variant>, Fault> {
    let variants = if optimise {
        grid(req)?
    } else {
        std::mem::take(&mut req.variants)
    };
    if !(2..=MAX_VARIANTS).contains(&variants.len()) || req.objectives.is_empty() {
        return Err("compare 2 to 64 variants with at least one objective".into());
    }
    let mut names = BTreeSet::new();
    let mut parametric = false;
    for candidate in &variants {
        if !valid_name(&candidate.name) || !names.insert(candidate.name.to_lowercase()) {
            return Err("each variant needs a unique name".into());
        }
        if candidate.overrides.is_some() == candidate.scene.is_some() {
            return Err("each variant needs exactly one of scene or overrides".into());
        }
        if let Some(settings) = &candidate.overrides {
            let plan = req
                .plan
                .as_ref()
                .ok_or("overrides require a parametric plan")?;
            parametric = true;
            for key in settings.keys() {
                if !plan["parameters"][key].is_number() {
                    return Err(
                        format!("override {key:?} must name a numeric parameter input").into(),
                    );
                }
            }
        }
    }
    if !parametric && (req.plan.is_some() || !req.groups.is_empty()) {
        return Err("plan and groups apply only to override variants".into());
    }
    Ok(variants)
}

fn build(source: &Snapshot, req: &Request, candidate: &Variant) -> Result<Snapshot, Fault> {
    if let Some(scene) = &candidate.scene {
        let model = Snapshot {
            scene: scene.clone(),
            groups: Default::default(),
        };
        project::validate(&model)?;
        return Ok(model);
    }
    let (model, _) = params::variant(
        source,
        req.plan.as_ref().ok_or("missing plan")?,
        candidate.overrides.as_ref().ok_or("missing overrides")?,
    )?;
    Ok(model)
}

struct Row {
    report: Value,
    // Convert maximization into minimization for both ordering and dominance.
    losses: Vec<f64>,
}

impl Row {
    fn valid(&self) -> bool {
        self.report["pass"] == true
    }

    fn order(&self, other: &Self) -> Ordering {
        other.valid().cmp(&self.valid()).then_with(|| {
            self.losses
                .iter()
                .zip(&other.losses)
                .map(|(a, b)| a.total_cmp(b))
                .find(|o| !o.is_eq())
                .unwrap_or(Ordering::Equal)
        })
    }

    fn dominates(&self, other: &Self) -> bool {
        let mut better = false;
        for (a, b) in self.losses.iter().zip(&other.losses) {
            if a > b {
                return false;
            }
            better |= a < b;
        }
        better
    }
}

fn row(candidate: &Variant, evaluation: &measure::Evaluation, objectives: &[Criterion]) -> Row {
    let evidence = &evaluation.report;
    let mut failed = Vec::new();
    let mut measurements = Vec::new();
    for (i, check) in evidence["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        measurements.push(&check["actual"]);
        if check["pass"] != true {
            failed.push(json!({"index":i,"reason":check["reason"]}));
        }
    }
    let mut report = json!({"name":candidate.name,"pass":evidence["pass"],
        "values":evaluation.scores,"measurements":measurements,"failedRequirements":failed});
    if let Some(settings) = &candidate.overrides {
        report["overrides"] = json!(settings);
    }
    if let Some(beam) = evidence.get("loadCase") {
        report["loadCase"] = json!({"pass":beam["pass"],"failures":beam["failures"],
            "safetyFactor":beam["safetyFactor"],"maxDeflectionMm":beam["maxDeflectionMm"],
            "massG":beam["massG"],"peakStressMpa":beam["criticalSection"]["vonMisesMpa"]});
    }
    if let Some(screen) = evidence.get("manufacture") {
        report["manufacturePass"] = screen["pass"].clone();
        if screen["pass"] != true {
            report["firstIssue"] = screen["issues"][0].clone();
        }
    }
    let losses = if report["pass"] == true {
        objectives
            .iter()
            .zip(&evaluation.scores)
            .map(|(c, &n)| {
                if c.direction == Some(Direction::Max) {
                    -n
                } else {
                    n
                }
            })
            .collect()
    } else {
        vec![]
    };
    Row { report, losses }
}

pub(super) fn run(s: &Session, mut req: Request, optimise: bool) -> Result<Value, Fault> {
    let variants = candidates(&mut req, optimise)?;
    let source = Snapshot {
        scene: s.scene(),
        groups: std::mem::take(&mut req.groups),
    };
    let mut rows: Vec<Row> = Vec::with_capacity(variants.len());
    let mut winning = None;
    let mut best: Option<usize> = None;
    let mut remaining = 4_000_000usize;
    for variant in variants {
        // A global search budget must abort the request, never discard later
        // valid variants and present an incomplete search as an optimum.
        let trial = match build(&source, &req, &variant) {
            Ok(model) => {
                let session = project::session(&model)?;
                let cost = session
                    .meshes()
                    .iter()
                    .map(|m| m.indices.len() / 3)
                    .sum::<usize>();
                remaining = remaining.checked_sub(cost).ok_or(
                    "variant search exceeds 4000000 generated triangles. Use fewer settings or simplify geometry"
                )?;
                measure::evaluate(&session, &req, false).map(|result| (model, result))
            }
            Err(e) => Err(e),
        };
        let candidate = match trial {
            Ok((model, result)) => {
                let current = row(&variant, &result, &req.objectives);
                if current.valid() && best.is_none_or(|i| current.order(&rows[i]).is_lt()) {
                    best = Some(rows.len());
                    if req.include_scene {
                        winning = Some(model);
                    }
                }
                current
            }
            Err(error) => {
                let reason: String = error.message.chars().take(512).collect();
                let mut report = json!({"name":variant.name,"pass":false,"error":reason});
                if let Some(values) = variant.overrides {
                    report["overrides"] = json!(values);
                }
                Row {
                    report,
                    losses: vec![],
                }
            }
        };
        rows.push(candidate);
    }
    rows.sort_by(Row::order);
    let passed = rows.iter().take_while(|row| row.valid()).count();
    let front: Vec<_> = rows[..passed]
        .iter()
        .filter(|row| !rows[..passed].iter().any(|other| other.dominates(row)))
        .map(|row| row.report["name"].clone())
        .collect();
    let mut report = json!({"pass":passed>0,"evaluated":rows.len(),"passed":passed,
        "best":if passed>0 { &rows[0].report } else { &Value::Null },
        "requirements":req.requirements,"objectives":req.objectives,"pareto":front});
    report["ranking"] = Value::Array(rows.into_iter().map(|row| row.report).collect());
    if let Some(model) = winning {
        report["scene"] = json!(model.scene);
        report["groups"] = json!(model.groups);
    }
    Ok(report)
}
