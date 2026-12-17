use super::super::source;
use super::{Bounds, Fault, Session, Settings, Value};
use crate::{
    model, params,
    project::{self, Snapshot},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Inputs<'a> {
    pub(super) models: Models<'a>,
    pub(super) names: Vec<String>,
    pub(super) limits: Bounds,
    pub(super) baseline: Settings,
    pub(super) keep: usize,
    pub(super) integers: BTreeSet<&'a str>,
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

pub(super) enum Models<'a> {
    Parametric { base: Snapshot, plan: &'a Value },
    Explicit(BTreeMap<String, Snapshot>),
}

impl Models<'_> {
    pub(super) fn build(&self, name: &str, settings: &Settings) -> Result<Snapshot, Fault> {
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

pub(super) fn prepare<'a>(
    s: &Session,
    a: &'a Value,
    repair: bool,
    compare: bool,
    visual: bool,
) -> Result<Inputs<'a>, Fault> {
    let (models, names, limits, baseline, budget) = if compare {
        let (models, names) = explicit(a)?;
        let count = names.len();
        (models, names, Bounds::new(), Settings::new(), count)
    } else {
        let limits = domains(a)?;
        let budget = count(
            a,
            "budget",
            if repair || visual { 32 } else { 128 },
            2,
            if visual { 64 } else { 512 },
        )?;
        let baseline = limits
            .keys()
            .map(|k| (k.clone(), a["plan"]["parameters"][k].as_f64().unwrap()))
            .collect();
        let base = source(s, a)?;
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
    let keep = count(a, "keep", if compare || repair { 1 } else { 3 }, 1, 8)?;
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
    let names = if compare {
        names
    } else {
        (1..=budget).map(|i| format!("trial-{i}")).collect()
    };

    Ok(Inputs {
        models,
        names,
        limits,
        baseline,
        keep,
        integers,
    })
}
