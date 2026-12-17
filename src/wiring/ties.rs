//! A tie encloses the actual wire envelopes across its full width. Dimensions
//! here are millimetres, converted to metres when creating editable sections.
mod band;
#[cfg(test)]
mod tests;

use super::spec::{range, Tie};
use crate::model::{
    math::{add, dot, scale, sub, unit, V},
    parse_color, Part,
};
use band::Band;
use serde_json::{json, Value};
use std::collections::HashSet;

type Route<'a> = (&'a str, &'a [V], f64);
const SIDES: usize = 32;

fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}

fn station(path: &[V], at: f64) -> Result<(V, V), String> {
    let mut distance = at
        * path
            .windows(2)
            .map(|p| length(sub(p[1], p[0])))
            .sum::<f64>();
    for p in path.windows(2) {
        let segment = sub(p[1], p[0]);
        let size = length(segment);
        if distance <= size {
            let axis = unit(segment).ok_or("degenerate tie segment")?;
            return Ok((add(p[0], scale(axis, distance)), axis));
        }
        distance -= size;
    }
    Err("invalid tie station".into())
}

pub(super) fn build(tie: &Tie, routes: &[Route<'_>]) -> Result<(Vec<Part>, Value), String> {
    if tie.wires.len() < 2 || tie.wires.len() > routes.len() {
        return Err("a tie requires two or more distinct wires from this plan".into());
    }
    if !(0. < tie.at && tie.at < 1.) {
        return Err("tie at must be a fraction strictly between 0 and 1".into());
    }
    let color = tie.color.as_deref().unwrap_or("#252C36");
    parse_color(Some(color))?;
    let width = range(tie.width_mm.unwrap_or(2.5), 0.5, 50., "width_mm")?;
    let thick = (width * 0.16).clamp(0.18, 1.6);
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    for wire in &tie.wires {
        if !seen.insert(wire) {
            return Err(format!("repeated wire {wire:?} in tie"));
        }
        selected.push(
            *routes
                .iter()
                .find(|r| r.0 == wire)
                .ok_or_else(|| format!("unknown tie wire {wire:?}"))?,
        );
    }
    let (origin, axis) = station(selected[0].1, tie.at)?;
    let mut band = Band::new(origin, axis, width);
    for route in selected {
        band.enclose(route)?;
    }
    let mut center = [0.; 3];
    let mut perimeter = 0.;
    for i in 0..SIDES {
        let p = band.corner(i, thick * 0.5);
        center = add(center, scale(p, 1. / SIDES as f64));
        perimeter += length(sub(p, band.corner((i + 1) % SIDES, thick * 0.5)));
    }
    let part = |suffix: &str, shape| Part {
        name: format!("{} · {suffix}", tie.name),
        color: Some(color.into()),
        material: None,
        shape,
    };
    let parts = vec![
        part("band", band.strap(thick)),
        part("latch", band.latch(thick)),
    ];
    Ok((
        parts,
        json!({"name":tie.name,"wires":tie.wires,"center_mm":center,
        "width_mm":width,"length_mm":perimeter,"color":color}),
    ))
}
