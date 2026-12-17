//! A panel kit with a through-bolted stack. Both the preview meshes and the
//! analytic CAD profiles are emitted from the same cut list in millimetres.
mod brief;
mod panels;

use super::{checks, json, selection, Fault, Session, Value};
use crate::model::{Part, Scene};
use brief::Specification;
use panels::drills;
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

pub(super) fn design(s: &Session, a: Value) -> Result<Value, Fault> {
    let req: Brief = serde_json::from_value(a.clone())?;
    let Specification {
        kind,
        dimensions: [w, h, d],
        thickness: t,
        drill,
        grip,
        vents,
        sealed,
        needs,
    } = brief::resolve(&req, &a)?;
    let plate = kind == "plate";
    let lid = kind == "enclosure";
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
