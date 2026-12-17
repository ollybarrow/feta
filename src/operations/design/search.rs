//! Deterministic, bounded search in the original plan's units. Dimension bindings,
//! semantic locks and all acceptance criteria remain fixed across iterations.
mod models;
mod ranking;
mod sampling;

use self::models::Inputs;
use self::ranking::penalty;
use self::sampling::{corrective, hints, point};
use super::{checks, json, Fault, Session, Value};
use crate::project;
use std::collections::BTreeMap;

type Settings = BTreeMap<String, f64>;
type Bounds = BTreeMap<String, [f64; 2]>;

struct Trial {
    name: String,
    settings: Settings,
    pass: bool,
    loss: f64,
    scores: Vec<f64>,
    keys: Vec<f64>,
    diagnostics: Value,
}

pub(super) fn run(s: &Session, op: &str, a: Value) -> Result<Value, Fault> {
    let repair = op == "repair_until_valid";
    let compare = op == "compare_prototypes";
    let visual = a.get("visual").is_some();
    let mut gates = checks::Gates::new(&a, false, !repair)?;
    if repair
        && gates.requirements.as_array().unwrap().is_empty()
        && !visual
        && a.get("manufacture").is_none()
        && a.get("loadCase").is_none()
    {
        return Err(
            "repair requires at least one fixed requirement, visual, manufacture or loadCase gate"
                .into(),
        );
    }

    let Inputs {
        models,
        names,
        limits,
        baseline,
        keep,
        integers,
    } = models::prepare(s, &a, repair, compare, visual)?;
    let budget = names.len();
    let quantize = |values: &mut Settings| {
        for &key in &integers {
            let [lo, hi] = limits[key];
            values.insert(key.into(), values[key].round().clamp(lo.ceil(), hi.floor()));
        }
    };
    let mut first_error = None;
    let mut evaluated_count = 0;
    let mut trials = Vec::<Trial>::new();
    let mut best = 0;
    let mut samples = 0;
    let mut local_round = 0;
    let mut remaining = if visual { 500_000usize } else { 4_000_000usize };
    for (index, name) in names.into_iter().enumerate() {
        let settings = if index == 0 || compare {
            baseline.clone()
        } else {
            let mut next = if repair {
                corrective(&trials[best], local_round, &limits)
            } else {
                baseline.clone()
            };
            local_round += 1;
            quantize(&mut next);
            while trials.iter().any(|t| t.settings == next) {
                if samples > budget * 12 {
                    break;
                }
                next = point(samples, &limits);
                quantize(&mut next);
                samples += 1;
            }
            if trials.iter().any(|t| t.settings == next) {
                break;
            }
            next
        };
        let evaluated = match models
            .build(&name, &settings)
            .and_then(|snap| Ok(project::session(&snap)?))
        {
            Ok(session) => {
                let total = session
                    .meshes()
                    .iter()
                    .map(|m| m.indices.len() / 3)
                    .sum::<usize>();
                remaining = remaining
                    .checked_sub(total)
                    .ok_or("search geometry budget exceeded. Reduce trials or simplify parts")?;
                gates.evaluate(&session, false)
            }
            Err(e) => Err(e),
        };
        let mut trial = Trial {
            name,
            settings,
            pass: false,
            loss: 1e9,
            scores: Vec::new(),
            keys: Vec::new(),
            diagnostics: Value::Null,
        };
        match evaluated {
            Ok((report, scores)) => {
                evaluated_count += 1;
                trial.pass = report["pass"] == true;
                trial.loss = penalty(&report);
                trial.keys = scores
                    .iter()
                    .zip(&gates.directions)
                    .map(|(x, d)| x * d)
                    .collect();
                trial.scores = scores;
                let actual: Vec<_> = report["checks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| &c["actual"])
                    .collect();
                trial.diagnostics = json!({"measurements":actual});
                for key in ["visual", "manufacture", "loadCase"] {
                    if report.get(key).is_some() {
                        trial.diagnostics[key] = report[key]["pass"].clone();
                    }
                }
                if !trial.pass {
                    let codes: Vec<_> = checks::findings(&report)
                        .iter()
                        .take(12)
                        .map(|c| c["code"].clone())
                        .collect();
                    trial.diagnostics["failures"] = json!(codes);
                    if repair {
                        trial.diagnostics["suggestions"] =
                            json!(hints(&a["plan"], &report, &limits));
                    }
                }
            }
            Err(e) => {
                if e.code == "inspection_budget" {
                    return Err(e);
                }
                trial.diagnostics =
                    json!({"error":e.message.chars().take(256).collect::<String>()});
                first_error.get_or_insert(e);
            }
        }
        if index > 0 && trial.order(&trials[best]).is_lt() {
            best = index;
        }
        trials.push(trial);
        if repair && trials[best].pass {
            break;
        }
    }
    if evaluated_count == 0 {
        return Err(first_error.unwrap_or_else(|| "no design could be evaluated".into()));
    }

    ranking::finish(
        &trials,
        best,
        evaluated_count,
        compare,
        keep,
        &models,
        &mut gates,
    )
}
