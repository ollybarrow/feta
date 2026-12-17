use super::{json, Brief, Fault, Value};

pub(super) struct Specification<'a> {
    pub(super) kind: &'a str,
    pub(super) dimensions: [f64; 3],
    pub(super) thickness: f64,
    pub(super) drill: f64,
    pub(super) grip: f64,
    pub(super) vents: usize,
    pub(super) sealed: bool,
    pub(super) needs: Value,
}

fn bounded(x: f64) -> bool {
    (0.5..=3000.).contains(&x)
}

pub(super) fn resolve<'a>(req: &'a Brief, a: &Value) -> Result<Specification<'a>, Fault> {
    let text = req.brief.trim().to_lowercase();
    if text.is_empty() || req.brief.chars().count() > 4096 {
        return Err("supply a brief of 1 to 4096 characters".into());
    }
    let has = |keyword: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| word == keyword)
    };
    let kind = match req.kind.as_deref() {
        Some(k) => k,
        None if has("enclosure") || has("case") || has("housing") || has("box") => "enclosure",
        None if has("tray") => "tray",
        None if has("plate") || has("panel") => "plate",
        _ => return Err(
            "choose kind enclosure, tray or plate. Use a native scene and plan for other products"
                .into(),
        ),
    };
    if !["enclosure", "tray", "plate"].contains(&kind) {
        return Err("unknown product kind".into());
    }
    let lid = kind == "enclosure";
    let plate = kind == "plate";
    let sealed = req.sealed.unwrap_or_else(|| {
        ["waterproof", "sealed", "watertight"]
            .iter()
            .any(|k| has(k))
    });
    let vents = req.vents.unwrap_or(if has("vented") { 4 } else { 0 });
    if vents > 20 {
        return Err("use at most 20 vents".into());
    }
    if sealed && (!lid || vents != 0 || req.port_mm.is_some() || req.mount_pattern_mm.is_some()) {
        return Err(
            "sealed requires a closed enclosure without slots, open ports or through-board mounts"
                .into(),
        );
    }
    if !lid && (req.port_mm.is_some() || vents != 0) {
        return Err("vents and portMm require a lid".into());
    }
    if plate && req.thickness_mm.is_some() {
        return Err("use sizeMm[1] for plate thickness".into());
    }
    if req.mount_pattern_mm.is_none() && req.mount_diameter_mm.is_some() {
        return Err("mountDiameterMm needs mountPatternMm".into());
    }
    let dimensions = req.size_mm.unwrap_or(if plate {
        [100., 3., 70.]
    } else {
        [92., 28., 64.]
    });
    let h = dimensions[1];
    let t = if plate {
        h
    } else {
        req.thickness_mm.unwrap_or(2.4)
    };
    let drill = req.mount_diameter_mm.unwrap_or(2.7);
    if !dimensions.into_iter().all(bounded)
        || !(0.5..=50.).contains(&t)
        || !bounded(drill)
        || req
            .port_mm
            .iter()
            .chain(&req.mount_pattern_mm)
            .flatten()
            .any(|&v| !bounded(v))
        || req.budget.is_some_and(|v| v <= 0. || v > 1e12)
        || req
            .purchased_cost
            .is_some_and(|v| !(0.0..=1e12).contains(&v))
    {
        return Err("check dimensions, thickness and cost ranges".into());
    }
    let grip = if plate {
        h
    } else if lid {
        h + 2. * t
    } else {
        h + t
    };
    let mut needs = a.get("engineering").cloned().unwrap_or_else(|| json!({}));
    for key in ["bolts", "gripMm", "volumeCm3"] {
        if needs.get(key).is_some() {
            return Err(format!("the model determines {key}").into());
        }
    }
    if !needs.is_object() {
        return Err("engineering must be an object".into());
    }
    if needs.get("process").is_none() {
        if let Some(process) = ["laser", "cnc", "fdm"].into_iter().find(|p| has(p)) {
            needs["process"] = json!(process);
        } else if needs.get("material").is_none() {
            needs["process"] = json!("fdm");
        }
    }
    needs["gripMm"] = json!(grip);
    Ok(Specification {
        kind,
        dimensions,
        thickness: t,
        drill,
        grip,
        vents,
        sealed,
        needs,
    })
}
