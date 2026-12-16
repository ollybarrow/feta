//! A panel kit with a through-bolted stack. Both the preview meshes and the
//! analytic CAD profiles are emitted from the same cut list in millimetres.
use super::{checks, json, selection, Fault, Session, Value};
use crate::model::{Part, Scene};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Brief {
    brief: String,
    kind: Option<String>,
    size_mm: Option<[f64; 3]>,
    thickness_mm: Option<f64>,
    mount_pattern_mm: Option<[f64; 2]>,
    mount_diameter_mm: Option<f64>,
    port_mm: Option<[f64; 2]>,
    vents: Option<usize>,
    sealed: Option<bool>,
    budget: Option<f64>,
    purchased_cost: Option<f64>,
}

#[derive(Default)]
struct Kit {
    features: Vec<Value>,
    parts: Vec<Part>,
    bom: Vec<Value>,
    metal: bool,
    min_web: f64,
}

type Cut = ([f64; 2], [f64; 2], bool);

impl Kit {
    fn panel(
        &mut self,
        id: &str,
        size: [f64; 2],
        y: [f64; 2],
        cuts: &[Cut],
        color: &str,
    ) -> Result<(), Fault> {
        let mut profiles = Vec::new();
        for (i, &(center, span, circle)) in cuts.iter().enumerate() {
            if (0..2).any(|j| center[j].abs() + span[j] * 0.5 > size[j] * 0.5 - self.min_web + 1e-9)
            {
                return Err(format!("{id}: cut {} leaves insufficient edge stock", i + 1).into());
            }
            for &(other, delta, _) in &cuts[..i] {
                if (0..2).all(|j| {
                    (center[j] - other[j]).abs() < (span[j] + delta[j]) * 0.5 + self.min_web - 1e-9
                }) {
                    return Err(format!(
                        "{id}: cutouts overlap or leave less than {} mm of stock",
                        self.min_web
                    )
                    .into());
                }
            }
            profiles.push(if circle {
                // Every panel starts with the same through-bolt pattern. Inner
                // mounting holes have a separate shared drill diameter.
                let drill = if i < 4 { "$bolt_drill" } else { "$mount_drill" };
                json!({"type":"circle","radius_mm":{"$div":[drill,2]},"center_mm":center})
            } else {
                json!({"type":"rectangle","size_mm":span,"center_mm":center})
            });
        }
        let sketch = format!("{id}_outline");
        let (origin, depth) = match id {
            "frame" => (json!("$thickness"), "$clear_height"),
            "lid" => (
                json!({"$add":["$thickness", "$clear_height"]}),
                "$thickness",
            ),
            _ => (json!(0), "$thickness"),
        };
        self.features.push(
            json!({"id":sketch,"op":"sketch","plane":"xz","origin_mm":[0,origin,0],
            "profile":{"type":"rectangle","size_mm":size},"holes":profiles}),
        );
        self.features
            .push(json!({"id":id,"op":"extrude","sketch":sketch,"distance_mm":depth}));
        self.parts.push(crate::electronics::drilled_panel(
            id, size, y, cuts, color, self.metal,
        )?);
        self.bom.push(json!({"name":id,"quantity":1,"blankMm":[size[0],y[1]-y[0],size[1]],"cutouts":cuts.len()}));
        Ok(())
    }
}

fn drills(cuts: &mut Vec<Cut>, [x, z]: [f64; 2], d: f64) {
    for a in [-0.5, 0.5] {
        for b in [-0.5, 0.5] {
            cuts.push(([x * a, z * b], [d, d], true));
        }
    }
}

fn bounded(x: f64) -> bool {
    (0.5..=3000.).contains(&x)
}

pub(super) fn design(s: &Session, a: Value) -> Result<Value, Fault> {
    let req: Brief = serde_json::from_value(a.clone())?;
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
    let [w, h, d] = dimensions;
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
    let selection = selection::select(needs)?;
    if selection["pass"] != true {
        return Ok(json!({"pass":false,"status":"no_hardware_or_stock","engineering":selection}));
    }
    let stock = &selection["selected"];
    let bolt = &selection["fastener"];
    let bore = bolt["holeMm"].as_f64().unwrap();
    let wall = stock["minWallMm"].as_f64().unwrap();
    // Keep the process minimum even if each bordering cut consumes
    // its nominal error allowance. Treat it as a per-edge allowance.
    let web = wall + 2. * stock["diameterErrorMm"].as_f64().unwrap();
    let land = if sealed { 3.0_f64.max(web) } else { web };
    let rim = (2. * bore + 2. * land).max(9.);
    let size = if plate {
        [w, d]
    } else {
        [w + 2. * rim, d + 2. * rim]
    };
    let pattern = [size[0] - rim, size[1] - rim];
    if pattern.iter().any(|&v| v <= bore + web) {
        return Err("too little space for four corner fasteners".into());
    }
    let mut kit = Kit {
        metal: stock["metal"] == true,
        min_web: web,
        ..Default::default()
    };
    let mut corners = Vec::new();
    drills(&mut corners, pattern, bore);
    let mut base = corners.clone();
    if let Some(spacing) = req.mount_pattern_mm {
        if (0..2).any(|i| spacing[i] + drill + 2. * web > [w, d][i]) {
            return Err("board mounting holes must fit within the opening".into());
        }
        drills(&mut base, spacing, drill);
    }
    kit.panel("base", size, [0., t], &base, "#183847")?;
    if !plate {
        let mut frame = corners.clone();
        frame.push(([0., 0.], [w, d], false));
        kit.panel("frame", size, [t, t + h], &frame, "#317D7A")?;
    }
    if lid {
        let mut openings = corners;
        let mut start = -d / 2. + web;
        let end = d / 2. - web;
        if let Some(port) = req.port_mm {
            if port[0] > w - 2. * web || port[1] > end - start {
                return Err("port must fit inside the lid's clear span".into());
            }
            let center = if vents == 0 { 0. } else { start + port[1] / 2. };
            openings.push(([0., center], port, false));
            start = center + port[1] / 2. + web;
        }
        if vents > 0 {
            let step = (end - start + web) / vents as f64;
            let gap = (step - web).min(3.);
            if gap < 1. || w * 0.15 < web {
                return Err("reduce vent count or increase available lid area".into());
            }
            for i in 0..vents {
                openings.push((
                    [0., start + step * i as f64 + gap / 2.],
                    [0.7 * w, gap],
                    false,
                ));
            }
        }
        kit.panel("lid", size, [t + h, grip], &openings, "#DEEBE4")?;
    }
    let ids: Vec<_> = kit.parts.iter().map(|p| p.name.as_str()).collect();
    let mut parameters = json!({"thickness":t,"bolt_drill":bore});
    if !plate {
        parameters["clear_height"] = json!(h);
    }
    if req.mount_pattern_mm.is_some() {
        parameters["mount_drill"] = json!(drill);
    }
    let design = json!({"version":1,"units":"mm","name":kind,"parameters":parameters,
        "features":kit.features,"outputs":ids});
    crate::cad::tools::run(s, "cad_history", json!({"design":design}))?;
    let mut model = Session::default();
    model.load(Scene {
        version: 1,
        name: kind.to_owned(),
        parts: kit.parts,
    })?;
    let mut rules = json!({"objectives":[{"metric":"volume_mm3"},{"metric":"mass_g"},{"metric":"cost"}],
        "densityGcm3":stock["densityGcm3"],"costPerKg":stock["pricePerKg"],
        "visual":a.get("visual").cloned().unwrap_or(json!({}))});
    for c in rules["objectives"].as_array_mut().unwrap() {
        c["direction"] = json!("min");
    }
    if a.get("requirements").is_some() {
        rules["requirements"] = a["requirements"].clone();
    }
    let mut checks = checks::Gates::new(&rules, false, true)?;
    let (report, scores) = checks.evaluate(&model, false)?;
    let quoted = scores[2] + req.purchased_cost.unwrap_or_default();
    let mut pending = Vec::new();
    if sealed {
        kit.bom.push(
            json!({"name":"sealant for both frame faces and bolt penetrations","quantity":1}),
        );
        pending.push("Choose a compatible sealant, seal both joints and bolt penetrations, and perform an ingress test. No IP rating is established.");
    }
    if req.budget.is_some() && req.purchased_cost.is_none() {
        pending.push(
            "Supply purchasedCost for hardware and any accessories to complete the cost check.",
        );
    }
    if t < wall || (!plate && h < wall) {
        pending.push("Selected stock is thinner than the nominal process minimum.");
    }
    let within_budget = req.budget.is_none_or(|v| quoted <= v);
    let pass = report["pass"] == true && within_budget && pending.is_empty();
    let mut steps = vec![
        "Fabricate and deburr the named bodies. Gauge the corner holes against the selected bolts.",
    ];
    if req.mount_pattern_mm.is_some() {
        steps.push("Install the payload on insulated standoffs using the inner mounting pattern. Check connector access.");
    }
    if !plate {
        steps.push("Align the frame and base with the four through holes.");
    }
    if sealed {
        steps.push("Apply sealant to both frame faces and bolt penetrations per its datasheet.");
    }
    if lid {
        steps.push("Fit the lid with all openings clear of the contents.");
    }
    steps.push("Fit the four through-bolts and nuts. Tighten diagonally and verify joint preload, access and clearance.");
    kit.bom.push(json!({"name":bolt["designation"],"quantity":4,"description":"Class 8.8 through-bolt with matching nut"}));
    Ok(
        json!({"kind":kind,"pass":pass,"status":if !within_budget||report["pass"]!=true {"failed_checks"} else if !pending.is_empty() {"needs_review"}else{"checks_passed"},
        "design":design,"scene":model.scene(),"recipe":{"op":"design_product","args":a},
        "engineering":selection,"bom":kit.bom,"assembly":steps,"pending":pending,"verification":report,
        "envelopeMm":[size[0],grip,size[1]],"boltPatternMm":pattern,"minCutWebMm":web,"sealLandMm":if sealed{Some(land)}else{None},
        "cost":{"solidStock":scores[2],"purchased":req.purchased_cost,"subtotal":quoted,"withinBudget":req.budget.map(|_|within_budget),
            "basis":"Mesh estimate of net solid stock and supplied purchase quote. Excludes scrap, labour, tooling, assembly and delivery."},
        "volumeCm3":scores[0]/1000.,"massG":scores[1],
        "limits":"Concept for the requested panel kit. Only explicit numerical inputs are checked. Confirm the payload envelope, hardware, cooling, tolerances and any sealing on a prototype. Dimensions exclude protruding hardware. Volume, mass, cost and checks use the tessellated scene. CAD circles are analytic."}),
    )
}
