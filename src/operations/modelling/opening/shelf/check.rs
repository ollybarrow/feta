//! Check actual bearing and floor contact, including both ends of every empty bore.
use super::{super::verify, Bore, Pattern, Pocket, Result, Session, V};
use crate::{
    glb,
    inspect::import,
    model::Mesh,
    operations::{spatial, surface_error},
};
use serde_json::{json, Value};
use std::f64::consts::TAU;

fn points(p: &Pattern, panel: &Mesh, row: &[Bore]) -> Vec<V> {
    let k = p.axis;
    let mut probes = vec![];
    for b in row {
        probes.push(b.floor);
        let mut back = b.center;
        back[k] = panel
            .indices
            .iter()
            .map(|&i| f64::from(panel.positions[i as usize][k]) * b.direction)
            .fold(f64::INFINITY, f64::min)
            * b.direction;
        probes.push(back);
        for i in 0..32 {
            let (sin, cos) = ((i as f64 + 0.25) * TAU / 32.).sin_cos();
            for t in [0.1, 0.5, 0.9] {
                let mut q = b.center;
                q[k] -= t * p.depth * b.direction;
                q[1] += sin * (p.radius + p.clearance);
                q[2 - k] += cos * (p.radius + p.clearance);
                probes.push(q);
            }
        }
    }
    probes
}

fn support(panel: &Mesh, shelf: &Mesh, pin: &Mesh, b: &Bore, k: usize) -> Result<()> {
    let mut penetration = f64::INFINITY;
    let mut top = f64::NEG_INFINITY;
    for &i in &pin.indices {
        let v = pin.positions[i as usize].map(f64::from);
        penetration = penetration.min((v[k] - b.floor[k]) * b.direction);
        top = top.max(v[1]);
    }
    let underside = shelf
        .indices
        .iter()
        .map(|&i| f64::from(shelf.positions[i as usize][1]))
        .fold(f64::INFINITY, f64::min);
    if penetration.abs() > 1e-6
        || verify::gap(panel, pin, 0.)? > 0.001
        || (underside - top).abs() > 0.000025
        || verify::gap(shelf, pin, 0.)? > 0.025
    {
        return Err(format!(
            "pin {:?} must seat on its floor and support the shelf",
            pin.name
        )
        .into());
    }
    Ok(())
}

pub(super) fn measure(p: &Pattern, checked: &Session, cuts: &[Vec<Pocket>]) -> Result<Vec<Value>> {
    let native = checked.meshes();
    let packed = import::glb(&glb::packed(&native)?)?;
    let find = |set: &[&Mesh], name: &str| {
        set.iter()
            .position(|m| m.name == name)
            .ok_or("missing pin assembly part")
    };
    let decoded: Vec<_> = packed.meshes.iter().collect();
    let mut reports = vec![];
    let k = p.axis;
    let axes = if k == 0 { [1, 2, 0] } else { [0, 1, 2] };
    for (side, &part) in p.panels.iter().enumerate() {
        let panel = native[part];
        let probes = points(p, panel, &p.rows[side]);
        for m in [panel, decoded[find(&decoded, &panel.name)?]] {
            if !spatial::inspect(m)["volumeM3"].is_number()
                || surface_error::measure(m, &probes, 0.00005)?["pass"] != true
            {
                return Err(format!("unverified drilling geometry on {:?}", m.name).into());
            }
        }
        for (b, cut) in p.rows[side].iter().zip(&cuts[side]) {
            let shelf = &native[b.shelf].name;
            let mm = |v: V| v.map(|x| x * 1000.);
            let mut report = json!({"panel":panel.name,"shelf":shelf,"pin":b.pin,
                "offsetMm":b.offset,"centerMm":mm(b.center),"floorMm":mm(b.floor)});
            if let Some(name) = &b.pin {
                for (set, key) in [(&native, "gapMm"), (&decoded, "packedGapMm")] {
                    let pin = set[find(set, name)?];
                    support(
                        set[find(set, &panel.name)?],
                        set[find(set, shelf)?],
                        pin,
                        b,
                        k,
                    )?;
                    let gap = verify::projection(pin, axes, &cut.ring, p.clearance * 1000.)?;
                    report[key] = json!(gap);
                }
            }
            reports.push(report);
        }
    }
    Ok(reports)
}
