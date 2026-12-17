//! Route each net in order. Later automatic routes see all earlier wires.
use super::{append, auto, clearance, route, sleeve, spec::range, Connector, Netlist, Plan};
use crate::{
    model::{self, math::V, Part, Ring, Shape, Surface},
    session::Session,
};
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) struct Run<'a> {
    pub name: &'a str,
    pub points: Vec<V>,
    pub radius: f64,
    ignore: Vec<String>,
}

impl Run<'_> {
    fn cable(&self) -> clearance::Cable<'_> {
        clearance::Cable {
            name: self.name,
            points: &self.points,
            radius: self.radius,
            ignore: &self.ignore,
        }
    }
}

pub(super) struct Batch<'a> {
    pub runs: Vec<Run<'a>>,
    pub wires: Vec<Value>,
    pub sleeves: Vec<Value>,
    pub warnings: Vec<String>,
    pub total_cut: f64,
    pub total_route: f64,
}

pub(super) fn build<'a>(
    plan: &'a Plan,
    graph: &Netlist,
    connectors: &[Connector],
    hardware: &[Vec<String>],
    session: &mut Session,
    used: &mut HashSet<String>,
) -> Result<Batch<'a>, String> {
    let obstacle_count = session.meshes().len();
    let mut warnings = graph.warnings.clone();
    let mut runs = vec![];
    let mut wires = vec![];
    let mut sleeves = vec![];
    let mut total_cut = 0.;
    let mut total_route = 0.;
    for (w, &(a, b)) in plan.wires.iter().zip(&graph.links) {
        let (first, second) = (&graph.pins[a], &graph.pins[b]);
        let (i, j) = (first.connector, second.connector);
        let insulated = w
            .diameter()
            .map_err(|e| format!("wire {:?}: {e}", w.name))?;
        let diameter = match &w.sleeve {
            Some(cover) => insulated + 2. * range(cover.wall_mm, 0.01, 10., "sleeve wall_mm")?,
            None => insulated,
        };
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
        let ignore: Vec<_> = hardware[i].iter().chain(&hardware[j]).cloned().collect();
        let automatic = w.via_mm.is_empty() && w.auto_route.unwrap_or(plan.auto_route);
        let (mut r, guides) = if automatic {
            let obstacles: Vec<_> = session
                .meshes()
                .into_iter()
                .take(obstacle_count)
                .filter(|m| !ignore.contains(&m.name))
                .collect();
            let cables: Vec<_> = runs.iter().map(Run::cable).collect();
            auto::build(auto::Request {
                start: first.position,
                start_exit: connectors[i].exit,
                end: second.position,
                end_exit: connectors[j].exit,
                lead,
                bend,
                diameter,
                clearance: plan.clearance_mm,
                obstacles: &obstacles,
                cables: &cables,
            })
        } else {
            route::build(
                first.position,
                connectors[i].exit,
                second.position,
                connectors[j].exit,
                &w.via_mm,
                lead,
                bend,
                diameter,
            )
            .map(|path| (path, w.via_mm.clone()))
        }
        .map_err(|e| format!("wire {:?}: {e}", w.name))?;
        for k in [i, j] {
            let c = &connectors[k];
            if c.kind != "anchor" && diameter > c.pitch_mm * 0.72 {
                r.warnings.push(format!(
                    "Check wire fit at {}. The outside diameter exceeds 72% of the pin pitch.",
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
                radius: [insulated / 2000.; 2],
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
        append(session, used, part)?;
        if let Some(cover) = &w.sleeve {
            let (part, mut entry) = sleeve::build(&w.name, cover, insulated, &r.points)?;
            append(session, used, part)?;
            entry["length_mm"] = json!(r.length);
            sleeves.push(entry);
        }
        wires.push(
            json!({"name":w.name,"net":first.net,"from":w.from,"to":w.to,
            "color":color,"awg":w.awg,"diameter_mm":insulated,"outside_mm":diameter,"lead_mm":lead,"bend_mm":bend,
            "auto_route":automatic,"via_mm":guides,"route_mm":r.length,"slack_percent":slack,"allowance_mm":allowance,"cut_mm":cut,
            "min_bend_mm":r.min_bend,"points_mm":r.points,"warnings":r.warnings}),
        );
        runs.push(Run {
            name: &w.name,
            points: r.points,
            radius: diameter / 2.,
            ignore,
        });
    }
    let cables: Vec<_> = runs.iter().map(Run::cable).collect();
    warnings.extend(clearance::check(
        &cables,
        &session.meshes()[..obstacle_count],
        plan.clearance_mm,
    ));
    Ok(Batch {
        runs,
        wires,
        sleeves,
        warnings,
        total_cut,
        total_route,
    })
}
