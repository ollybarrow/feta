//! Compile a pin-to-pin harness into a copy of an ordinary Feta scene.
mod auto;
mod clearance;
mod connector;
mod diagram;
mod nets;
mod output;
mod route;
mod sleeve;
mod spec;
mod ties;
mod tray;
mod wires;

use crate::{
    model::{Part, Scene},
    operations::{Fault, MAX_SCENE_BYTES},
    session::Session,
};
use nets::Netlist;
use serde_json::{json, Value};
pub use spec::catalog;
use spec::{Connector, Plan};
use std::{collections::HashSet, path::Path};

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
    let mut trays = vec![];
    for t in &plan.trays {
        let (parts, entry) = tray::build(t).map_err(|e| format!("tray {:?}: {e}", t.name))?;
        for part in parts {
            append(&mut session, &mut used, part)?;
        }
        trays.push(entry);
    }
    let graph = Netlist::build(plan, &connectors, coords)?;
    let wires::Batch {
        runs,
        wires,
        sleeves,
        warnings,
        total_cut,
        total_route,
    } = wires::build(
        plan,
        &graph,
        &connectors,
        &hardware,
        &mut session,
        &mut used,
    )?;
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
        "connectors":graph.connectors(&connectors),"wires":wires,"nets":graph.nets,"ties":bands,"trays":trays,"sleeves":sleeves,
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
