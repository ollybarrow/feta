//! Deterministic, bounded search in the original plan's units. Dimension bindings,
//! semantic locks and all acceptance criteria remain fixed across iterations.
use super::{checks, json, source, Fault, Session, Value};
use crate::{
    model, params,
    project::{self, Snapshot},
    protocol::MAX_INPUT,
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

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

impl Trial {
    fn order(&self, b: &Self) -> Ordering {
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

fn count(a: &Value, key: &str, default: usize, min: usize, max: usize) -> Result<usize, Fault> {
    let Some(v) = a.get(key) else {
        return Ok(default);
    };
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{key} must be between {min} and {max}").into())
}

fn domains(a: &Value) -> Result<Bounds, Fault> {
    let bounds: Bounds = serde_json::from_value(a["ranges"].clone())?;
    if !(1..=8).contains(&bounds.len()) {
        return Err("search needs one to eight input ranges".into());
    }
    for (key, &[lo, hi]) in &bounds {
        let value = a["plan"]["parameters"][key]
            .as_f64()
            .ok_or_else(|| format!("{key} must name a numeric plan input"))?;
        if lo >= hi || !(lo..=hi).contains(&value) || !(hi - lo).is_finite() {
            return Err(format!(
                "{key}: use increasing finite bounds containing the original input"
            )
            .into());
        }
    }
    Ok(bounds)
}

// Coprime radical inverses cover high-dimensional boxes without materialising
// an exponentially large grid. The first trials also exercise both extremes.
fn fraction(mut i: usize, base: usize) -> f64 {
    let mut scale = 1.;
    let mut value = 0.;
    while i != 0 {
        scale /= base as f64;
        value += (i % base) as f64 * scale;
        i /= base;
    }
    value
}

fn point(index: usize, bounds: &Bounds) -> Settings {
    bounds
        .iter()
        .enumerate()
        .map(|(j, (k, &[lo, hi]))| {
            let v = match index {
                0 => lo,
                1 => hi,
                _ => lo + (hi - lo) * fraction(index - 1, [2, 3, 5, 7, 11, 13, 17, 19][j]),
            };
            (k.clone(), v.clamp(lo, hi))
        })
        .collect()
}

fn corrective(best: &Trial, round: usize, bounds: &Bounds) -> Settings {
    let mut next = best.settings.clone();
    if round == 0 {
        // A direct binding offers an exact first suggestion for a box span.
        // The full model is always regenerated and measured again.
        if let Some(hints) = best.diagnostics["suggestions"].as_object() {
            for (name, value) in hints {
                let [lo, hi] = bounds[name];
                next.insert(name.clone(), value.as_f64().unwrap().clamp(lo, hi));
            }
            if next != best.settings {
                return next;
            }
        }
    }
    let (key, &[lo, hi]) = bounds.iter().nth((round / 2) % bounds.len()).unwrap();
    let sign = if round % 2 == 0 { 1. } else { -1. };
    let level = 1 + (round / (2 * bounds.len())).min(45) as i32;
    next.insert(
        key.clone(),
        (next[key] + sign * (hi - lo) * 2_f64.powi(-level)).clamp(lo, hi),
    );
    next
}

fn hints(plan: &Value, report: &Value, bounds: &Bounds) -> Settings {
    let mut hints = Settings::new();
    for row in report["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["pass"] == false)
    {
        let axis = match row["metric"].as_str() {
            Some("span_x_mm") => 0,
            Some("span_y_mm") => 1,
            Some("span_z_mm") => 2,
            _ => continue,
        };
        let Some(target) = row[if row["reason"] == "below_min" {
            "min"
        } else {
            "max"
        }]
        .as_f64() else {
            continue;
        };
        for binding in plan["dimensions"].as_array().into_iter().flatten() {
            if binding["part"] != row["part"] || binding["path"] != format!("/shape/size/{axis}") {
                continue;
            }
            if let Some(name) = binding["value"]
                .as_str()
                .and_then(|v| v.strip_prefix('$'))
                .filter(|n| bounds.contains_key(*n))
            {
                hints.insert(name.into(), target / 1000.);
            }
        }
    }
    hints
}

fn penalty(report: &Value) -> f64 {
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

enum Models<'a> {
    Parametric { base: Snapshot, plan: &'a Value },
    Explicit(BTreeMap<String, Snapshot>),
}

impl Models<'_> {
    fn build(&self, name: &str, settings: &Settings) -> Result<Snapshot, Fault> {
        match self {
            Self::Parametric { base, plan } => Ok(params::variant(base, plan, settings)?.0),
            Self::Explicit(items) => Ok(items[name].clone()),
        }
    }
}

fn explicit(a: &Value) -> Result<(Models<'_>, Vec<String>), Fault> {
    let entries = a["prototypes"]
        .as_array()
        .filter(|v| (2..=32).contains(&v.len()))
        .ok_or("supply 2 to 32 prototypes")?;
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    let mut models = BTreeMap::new();
    for p in entries {
        let name = p["name"]
            .as_str()
            .filter(|v| model::valid_name(v) && seen.insert(v.to_lowercase()))
            .ok_or("use unique prototype names")?;
        if !p["scene"].is_object() || p.as_object().unwrap().len() != 2 {
            return Err("each prototype needs exactly name and scene".into());
        }
        let scene = serde_json::from_value(p["scene"].clone())?;
        let item = Snapshot {
            scene,
            groups: Default::default(),
        };
        project::validate(&item)?;
        models.insert(name.to_owned(), item);
        names.push(name.to_owned());
    }
    Ok((Models::Explicit(models), names))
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
    let (models, names, limits, baseline, budget) = if compare {
        let (models, names) = explicit(&a)?;
        let count = names.len();
        (models, names, Bounds::new(), Settings::new(), count)
    } else {
        let limits = domains(&a)?;
        let budget = count(
            &a,
            "budget",
            if repair || visual { 32 } else { 128 },
            2,
            if visual { 64 } else { 512 },
        )?;
        let baseline = limits
            .keys()
            .map(|k| (k.clone(), a["plan"]["parameters"][k].as_f64().unwrap()))
            .collect();
        let base = source(s, &a)?;
        (
            Models::Parametric {
                base,
                plan: &a["plan"],
            },
            vec![],
            limits,
            baseline,
            budget,
        )
    };
    let keep = count(&a, "keep", if compare || repair { 1 } else { 3 }, 1, 8)?;
    let integers: BTreeSet<_> = a["plan"]["dimensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| {
            matches!(
                d["path"].as_str().and_then(|path| path.rsplit('/').next()),
                Some("count" | "segments")
            )
        })
        .filter_map(|d| d["value"].as_str()?.strip_prefix('$'))
        .filter(|name| limits.contains_key(*name))
        .collect();
    if integers.iter().any(|name| {
        let [lo, hi] = limits[*name];
        lo.ceil() > hi.floor()
    }) {
        return Err("a count or segment range contains no integers".into());
    }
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
    let names = if compare {
        names
    } else {
        (1..=budget).map(|i| format!("trial-{i}")).collect()
    };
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
