//! Pre-compensate native geometry for process allowances and uniform shrinkage.
use super::{limits, Adjustment, Bounds};
use crate::{
    model::{Lathe, Part, Shape},
    semantic::Transform,
};

fn allowances(spec: &mut Lathe, bore: f64, shaft: f64) -> Result<(), String> {
    let (inner, outer) = limits(spec);
    // A global radial edit is ambiguous on steps, tapers and blind holes.
    // Restrict the edit to a rectangular sleeve or a solid round pin.
    let p = &spec.profile;
    if p.len() != 4
        || inner == outer
        || (!spec.closed && (p[0][1] != 0. || p[3][1] != 0.))
        || (0..4).any(|i| {
            let [x, r] = p[i];
            let [y, s] = p[(i + 1) % 4];
            (x == y) == (r == s)
        })
    {
        return Err("diameter allowances need a simple circular pin or straight sleeve".into());
    }
    if bore != 0. && !spec.closed {
        return Err("cannot change a bore on a solid pin".into());
    }
    let new_inner = inner + bore / 2000.;
    let new_outer = outer + shaft / 2000.;
    if new_outer <= new_inner || (spec.closed && new_inner <= 0.) {
        return Err("allowance would close the bore or remove the wall".into());
    }
    for [_, radius] in &mut spec.profile {
        *radius = if *radius == inner {
            new_inner
        } else {
            new_outer
        };
    }
    Ok(())
}

pub(super) fn adjust(part: &mut Part, bounds: &Bounds, edit: &Adjustment) -> Result<f64, String> {
    if !(0.0..100.0).contains(&edit.shrink_percent) {
        return Err("shrink_percent must be at least zero and below 100".into());
    }
    if edit.bore_allowance_mm != 0. || edit.shaft_allowance_mm != 0. {
        let Shape::Lathe(spec) = &mut part.shape else {
            return Err("diameter allowances require a native lathe".into());
        };
        allowances(spec, edit.bore_allowance_mm, edit.shaft_allowance_mm)?;
    }
    let retained = 1. - edit.shrink_percent / 100.;
    if retained != 1. {
        let pivot = match &part.shape {
            Shape::Box { center, .. } | Shape::Ellipsoid { center, .. } => *center,
            Shape::Lathe(spec) => spec.origin,
            _ => bounds.center(),
        };
        Transform {
            scale: 1. / retained,
            pivot,
            offset: [0.; 3],
        }
        .apply(&mut part.shape);
    }
    Ok(retained)
}
