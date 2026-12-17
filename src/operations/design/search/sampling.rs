use super::{Bounds, Settings, Trial, Value};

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

pub(super) fn point(index: usize, bounds: &Bounds) -> Settings {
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

pub(super) fn corrective(best: &Trial, round: usize, bounds: &Bounds) -> Settings {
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

pub(super) fn hints(plan: &Value, report: &Value, bounds: &Bounds) -> Settings {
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
