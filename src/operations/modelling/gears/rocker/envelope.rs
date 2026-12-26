//! Conservative full-turn space claims for the assembled mechanism.
use super::{arg, linkage::layout::Layout, pin, Edit, Pair, Result, Value};
use crate::{collision::bvh::Bounds, model::math::V};

pub(super) fn check(
    edit: &Edit,
    names: &[String; 6],
    pair: &Pair,
    layout: &Layout,
    args: &Value,
) -> Result<()> {
    let [u, v, k] = pair.plane.axes();
    let rocker = pin(&edit.scene.parts[edit.selected[2]])?.center;
    let reach = arg::<f64>(args, "rockerMm")? / 1000.;
    let half = arg::<f64>(args, "widthMm")? / 2000.;
    let thickness = arg::<f64>(args, "thicknessMm")? / 1000.;
    let radii = pair.teeth.map(|n| (n as f64 / 2. + 1.) * pair.module);
    let [a, b] = pair.center;
    let distance = |p: V| (rocker[u] - p[u]).hypot(rocker[v] - p[v]);
    if distance(a) <= radii[0] + reach + half || distance(b) <= radii[1] + reach + half {
        return Err("rocker sweep must clear both gear tips".into());
    }

    let bottom = layout.layer - thickness / 2.;
    let top = layout.bridge + thickness;
    let region = |p: V, r: f64, lo: f64, hi: f64| {
        let mut low = p;
        let mut high = p;
        low[k] = lo;
        high[k] = hi;
        for i in [u, v] {
            low[i] -= r;
            high[i] += r;
        }
        Bounds { low, high }
    };
    // The rod lies in the convex hull of its endpoint discs. Its upper
    // layer clears all three axles. Only the studs bridge the two layers.
    let throw = (layout.stud_center[0] - b[u]).hypot(layout.stud_center[1] - b[v]);
    let rod_end = region(b, throw + half, layout.bridge, top);
    let arm_end = region(rocker, reach + half, layout.bridge, top);
    let sweeps = [
        region(a, radii[0], bottom, bottom + thickness),
        region(b, radii[1], bottom, bottom + thickness),
        region(b, throw + layout.stud_bore, bottom, top),
        region(rocker, reach + half, bottom, top),
        Bounds::of([rod_end.low, rod_end.high, arm_end.low, arm_end.high]),
    ];
    for (i, bounds) in edit.bounds.iter().enumerate() {
        let name = &edit.scene.parts[i].name;
        if edit.selected.contains(&i) || names.contains(name) {
            continue;
        }
        if sweeps
            .iter()
            .any(|s| (0..3).all(|j| bounds.low[j] < s.high[j] && s.low[j] < bounds.high[j]))
        {
            return Err(format!("drive sweep may hit fixed part {name:?}").into());
        }
    }
    Ok(())
}
