use super::{checks, json, models::Models, Fault, Trial, Value};
use crate::{project, protocol::MAX_INPUT};
use std::cmp::Ordering;

impl Trial {
    pub(super) fn order(&self, b: &Self) -> Ordering {
        b.pass
            .cmp(&self.pass)
            .then_with(|| self.loss.total_cmp(&b.loss))
            .then_with(|| {
                self.keys
                    .iter()
                    .zip(&b.keys)
                    .map(|(a, b)| a.total_cmp(b))
                    .find(|o| !o.is_eq())
                    .unwrap_or(Ordering::Equal)
            })
    }

    fn dominates(&self, b: &Self) -> bool {
        self.pass
            && self.keys.iter().zip(&b.keys).all(|(a, b)| a <= b)
            && self.keys.iter().zip(&b.keys).any(|(a, b)| a < b)
    }

    fn row(&self) -> Value {
        json!({"name":self.name,"overrides":self.settings,"pass":self.pass,"values":self.scores,
            "violation":self.loss,"evidence":self.diagnostics})
    }
}

pub(super) fn penalty(report: &Value) -> f64 {
    let mut total = 0.;
    for c in report["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["pass"] != true)
    {
        let bound = &c[if c["reason"] == "below_min" {
            "min"
        } else {
            "max"
        }];
        total += match (c["actual"].as_f64(), bound.as_f64()) {
            (Some(x), Some(y)) => ((x - y).abs() / y.abs().max(1e-9)).min(1e6),
            _ => 1e6,
        };
    }
    for k in ["loadCase", "manufacture", "visual"] {
        if report[k]["pass"] == false {
            total += 1.;
        }
    }
    total
}

pub(super) fn finish(
    trials: &[Trial],
    best: usize,
    evaluated_count: usize,
    compare: bool,
    keep: usize,
    models: &Models<'_>,
    gates: &mut checks::Gates,
) -> Result<Value, Fault> {
    let mut ranked: Vec<_> = trials.iter().filter(|t| t.pass).collect();
    ranked.sort_by(|a, b| a.order(b));
    let pareto: Vec<_> = ranked
        .iter()
        .filter(|t| !ranked.iter().any(|r| r.dominates(t)))
        .map(|t| &t.name)
        .collect();
    let mut result = json!({"pass":!ranked.is_empty(),"evaluated":trials.len(),"measured":evaluated_count,"passed":ranked.len(),"pareto":pareto,
        "requirements":gates.requirements,"objectives":gates.objectives,"trials":trials.iter().map(Trial::row).collect::<Vec<_>>(),
        "ranking":ranked.iter().map(|t|&t.name).collect::<Vec<_>>(),
        "status":if ranked.is_empty(){if compare {"none_feasible"}else{"search_exhausted"}}else{"verified"}});
    if ranked.is_empty() {
        result["closestAttempt"] = trials[best].row();
        return Ok(result);
    }
    let mut accepted = Vec::new();
    let mut room = MAX_INPUT * 3 / 4;
    for t in ranked.iter().take(keep) {
        let model = models.build(&t.name, &t.settings)?;
        if !compare && !accepted.is_empty() {
            let scene = serde_json::to_value(&model.scene)?;
            if accepted.iter().any(|prior: &Value| prior["scene"] == scene) {
                result["duplicateGeometry"] = json!(true);
                continue;
            }
        }
        let session = project::session(&model)?;
        let (report, scores) = gates.evaluate(&session, false)?;
        if report["pass"] != true || scores != t.scores {
            return Err("winner changed on replay".into());
        }
        let proposal = json!({"name":t.name,"overrides":t.settings,"values":scores,"scene":model.scene,"groups":model.groups});
        let size = serde_json::to_vec(&proposal)?.len();
        let Some(free) = room.checked_sub(size) else {
            if accepted.is_empty() {
                return Err("selected scene exceeds the inline response budget".into());
            }
            result["truncated"] = json!(true);
            break;
        };
        room = free;
        if accepted.is_empty() {
            result["verification"] = report;
        }
        accepted.push(proposal);
    }
    result["best"] = accepted.remove(0);
    result["alternatives"] = Value::Array(accepted);
    Ok(result)
}
