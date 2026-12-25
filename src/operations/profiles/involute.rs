//! Unshifted external spur teeth. All lengths use the same units.
use super::{check, polar, Fault, Point, TAU};

pub(in crate::operations) fn outline(
    teeth: usize,
    module: f64,
    bore: f64,
    phase: f64,
    backlash: f64,
) -> Result<Vec<Point>, Fault> {
    let pitch = module * teeth as f64 / 2.;
    let base = pitch * 20_f64.to_radians().cos();
    let root = pitch - 1.25 * module;
    let tip = pitch + module;
    let step = TAU / teeth as f64;
    check(
        bore < root * (step / 2.).cos(),
        "bore must clear the tooth roots",
    )?;
    // Split the pair's circular backlash equally between wheels and
    // between flanks. Below the base use radial, unfilleted extensions.
    let half = step / 4. - backlash / (4. * pitch);
    let inv = |r: f64| {
        let alpha = (base / r).min(1.).acos();
        alpha.tan() - alpha
    };
    let edge = |r| half + inv(pitch) - inv(r);
    check(edge(tip) > 0., "backlash leaves no tooth tip")?;
    let mut pts = Vec::new();
    // Keep the isolated sketch's original sampling. For a pair put a
    // vertex exactly at pitch so a chord cannot add to the specified lash.
    let first = root.max(base);
    let segments = if backlash == 0. { 4 } else { 10 };
    let at_pitch = ((pitch - first) * segments as f64 / (tip - first)).round() as usize;
    for i in 0..teeth {
        let mid = phase + i as f64 * step;
        let flank = |j: usize, side: f64| {
            let r = if backlash > 0. && j == at_pitch {
                pitch
            } else {
                first + (tip - first) * j as f64 / segments as f64
            };
            polar(r, mid + side * edge(r))
        };
        if root < base {
            pts.push(polar(root, mid - edge(root)));
        }
        pts.extend((0..=segments).map(|j| flank(j, -1.)));
        pts.push(polar(tip, mid));
        pts.extend((0..=segments).rev().map(|j| flank(j, 1.)));
        if root < base {
            pts.push(polar(root, mid + edge(root)));
        }
        pts.push(polar(root, mid + step / 2.));
    }
    Ok(pts)
}
