//! Compile a pin-to-pin harness into a copy of an ordinary Feta scene.
mod clearance;
mod connector;
mod diagram;
mod nets;
mod output;
mod route;
mod spec;
mod ties;

use crate::{
    model::{self, math::V, Part, Ring, Scene, Shape, Surface},
    operations::{Fault, MAX_SCENE_BYTES},
    session::Session,
};
use nets::Netlist;
use serde_json::{json, Value};
pub use spec::catalog;
use spec::{range, Connector, Plan};
use std::{collections::HashSet, path::Path};

struct Run<'a> {
    name: &'a str,
    points: Vec<V>,
    radius: f64,
    ignore: Vec<String>,
}

fn append(s: &mut Session, used: &mut HashSet<String>, part: Part) -> Result<(), String> {
    if !used.insert(part.name.clone()) {
        return Err(format!(
            "wiring would replace existing part {:?}",
            part.name
        ));
    }
    s.put(part)?;
    Ok(())
}

fn assemble(base: &Session, plan: &Plan) -> Result<(Session, Value), String> {
    plan.validate()?;
    let mut scene = base.scene();
    scene.name = plan.name.clone();
    let mut used: HashSet<_> = scene.parts.iter().map(|p| p.name.clone()).collect();
    let mut session = Session::default();
    session.load(scene)?;
    let mut connectors = Vec::new();
    let mut coords = Vec::new();
    let mut hardware = Vec::new();
    let mut pin_count = 0;
    for mount in &plan.connectors {
        let c = mount.resolve(base)?;
        pin_count += c.pins.len();
        if pin_count > 512 {
            return Err("a harness supports at most 512 pins".into());
        }
        let (parts, positions) = connector::build(&c)?;
        let mut names = vec![];
        for part in parts {
            names.push(part.name.clone());
            append(&mut session, &mut used, part)?;
        }
        if let Some(name) = &c.part {
            names.push(name.clone())
        }
        hardware.push(names);
        coords.push(positions);
        connectors.push(c);
    }
    let obstacle_count = session.meshes().len();
    let graph = Netlist::build(plan, &connectors, coords)?;
    let mut warnings = graph.warnings.clone();
    let mut runs = vec![];
    let mut wires = vec![];
    let mut total_cut = 0.;
    let mut total_route = 0.;
    for (w, &(a, b)) in plan.wires.iter().zip(&graph.links) {
        let (first, second) = (&graph.pins[a], &graph.pins[b]);
        let (i, j) = (first.connector, second.connector);
        let diameter = w
            .diameter()
            .map_err(|e| format!("wire {:?}: {e}", w.name))?;
        let color = w.color.as_deref().unwrap_or("#3564AF");
        model::parse_color(Some(color))?;
        let lead = range(
            w.lead_mm.unwrap_or(4. * diameter),
            0.01,
            100_000.,
            "lead_mm",
        )?;
        let bend = range(
            w.bend_mm.unwrap_or(4. * diameter),
            diameter,
            100_000.,
            "bend_mm",
        )?;
        let slack = range(
            w.slack_percent.unwrap_or(plan.slack_percent),
            0.,
            100.,
            "slack_percent",
        )?;
        let allowance = range(
            w.allowance_mm.unwrap_or(plan.allowance_mm),
            0.,
            10000.,
            "allowance_mm",
        )?;
        let mut r = route::build(
            first.position,
            connectors[i].exit,
            second.position,
            connectors[j].exit,
            &w.via_mm,
            lead,
            bend,
            diameter,
        )
        .map_err(|e| format!("wire {:?}: {e}", w.name))?;
        for k in [i, j] {
            let c = &connectors[k];
            if c.kind != "anchor" && diameter > c.pitch_mm * 0.72 {
                r.warnings.push(format!(
                    "Check wire fit at {}. The insulation exceeds 72% of the pin pitch.",
                    c.name
                ));
            }
        }
        let cut = r.length * (1. + slack / 100.) + allowance;
        total_cut += cut;
        total_route += r.length;
        warnings.extend(r.warnings.iter().map(|m| format!("{}: {m}", w.name)));
        let rings = r
            .points
            .iter()
            .map(|v| Ring {
                center: v.map(|x| x / 1000.),
                radius: [diameter / 2000.; 2],
                twist: 0.,
            })
            .collect();
        let part = Part {
            name: w.name.clone(),
            color: Some(color.into()),
            material: Some(Surface {
                roughness: Some(0.48),
                ..Default::default()
            }),
            shape: Shape::Loft {
                rings,
                segments: Some(16),
            },
        };
        append(&mut session, &mut used, part)?;
        wires.push(
            json!({"name":w.name,"net":first.net,"from":w.from,"to":w.to,
            "color":color,"awg":w.awg,"diameter_mm":diameter,"lead_mm":lead,"bend_mm":bend,
            "route_mm":r.length,"slack_percent":slack,"allowance_mm":allowance,"cut_mm":cut,
            "min_bend_mm":r.min_bend,"points_mm":r.points,"warnings":r.warnings}),
        );
        runs.push(Run {
            name: &w.name,
            points: r.points,
            radius: diameter / 2.,
            ignore: hardware[i].iter().chain(&hardware[j]).cloned().collect(),
        });
    }
    let cables: Vec<_> = runs
        .iter()
        .map(|r| clearance::Cable {
            name: r.name,
            points: &r.points,
            radius: r.radius,
            ignore: &r.ignore,
        })
        .collect();
    warnings.extend(clearance::check(
        &cables,
        &session.meshes()[..obstacle_count],
        plan.clearance_mm,
    ));
    let routes: Vec<_> = runs
        .iter()
        .map(|r| (r.name, r.points.as_slice(), r.radius))
        .collect();
    let mut bands = vec![];
    for tie in &plan.ties {
        let (parts, report) =
            ties::build(tie, &routes).map_err(|e| format!("tie {:?}: {e}", tie.name))?;
        for part in parts {
            append(&mut session, &mut used, part)?;
        }
        bands.push(report);
    }
    if session.meshes().is_empty() {
        return Err("wiring plan produces no parts".into());
    }
    let report = json!({"name":plan.name,"pass":warnings.is_empty(),"warnings":warnings,
        "connectors":graph.connectors(&connectors),"wires":wires,"nets":graph.nets,"ties":bands,
        "clearance_mm":plan.clearance_mm,"total_cut_mm":total_cut,"total_route_mm":total_route,
        "parts":session.meshes().len(),"pins":pin_count});
    Ok((session, report))
}

/// Validate a plan and optionally publish a complete harness directory. The
/// active session remains unchanged. Inline callers can load the returned scene.
pub fn run(
    base: &Session,
    plan: Value,
    dest: Option<&Path>,
    inline_scene: bool,
) -> Result<Value, Fault> {
    let spec: Plan = serde_json::from_value(plan.clone())?;
    let (session, mut report) = assemble(base, &spec)?;
    let scene = session.scene();
    let data = serde_json::to_vec(&scene)?;
    if data.len() as u64 > MAX_SCENE_BYTES {
        return Err("wired scene exceeds 8 MiB. Split the harness into smaller groups.".into());
    }
    // Check the same serialization that clients will reopen.
    serde_json::from_slice::<Scene>(&data)?;
    if let Some(dest) = dest {
        output::publish(dest, base, &session, &data, &plan, &report)
    } else {
        if inline_scene {
            // Use the same decimal precision for f32 materials as the saved scene.
            report["scene"] = serde_json::from_slice(&data)?;
        }
        Ok(report)
    }
}
