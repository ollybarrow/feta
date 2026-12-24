//! Change the straight shank of a headed part. Profiles use local
//! [station, radius] pairs, in either traversal order.
use super::{Change, Result};
use crate::model::{
    math::{dot, scale, unit},
    Lathe,
};

/// Find the sole interior radial step. Orient a working copy from the
/// larger side (head) to the smaller side (tip), independently of the axis.
fn orient(p: &mut [[f64; 2]]) -> Result<(usize, bool)> {
    let n = p.len();
    if n < 5 || p[0][1] != 0. || p[n - 1][1] != 0. {
        return Err("a headed shank needs a solid pole-to-pole profile".into());
    }
    if p.iter().flatten().any(|v| !v.is_finite()) || p[1..n - 1].iter().any(|s| s[1] <= 0.) {
        return Err("invalid shank profile".into());
    }
    let mut steps = (1..n - 2).filter(|&i| p[i][0] == p[i + 1][0]);
    let i = steps.next().ok_or("no radial shoulder on this profile")?;
    if steps.next().is_some() || p[i][1] == p[i + 1][1] {
        return Err("expected a single distinct shoulder between head and shank".into());
    }
    if p[i][1] < p[i + 1][1] {
        p.reverse();
        Ok((n - 1 - i, true))
    } else {
        Ok((i + 1, false))
    }
}

pub(super) fn extend(spec: &mut Lathe, delta: f64) -> Result<Change> {
    if spec.closed {
        return Err("a closed lathe profile has no identifiable shank".into());
    }
    let axis = unit(spec.axis).ok_or("invalid lathe axis")?;
    let mut p = spec.profile.clone();
    let (start, reversed) = orient(&mut p)?;
    let [seat, radius] = p[start];
    let [end, outer] = p[start + 1];
    let sign = (end - seat).signum();
    // No undercuts, second heads or extra lands. A bevel may end at a
    // point or at a flat cap. Every tip station moves by the same amount.
    if radius != outer
        || end == seat
        || (seat - p[0][0]) * sign <= 0.
        || p.windows(2).any(|s| (s[1][0] - s[0][0]) * sign < 0.)
        || p[1..start].iter().any(|s| s[1] <= radius)
        || p[start + 1..].windows(2).any(|s| s[1][1] >= s[0][1])
    {
        return Err(
            "expected a wider head, one cylindrical shank and a flat or tapered tip".into(),
        );
    }
    let direction = scale(axis, sign);
    let cut = dot(spec.origin, direction) + sign * (seat + end) / 2.;
    let moved = end + sign * delta;
    if !delta.is_finite() || moved == end || (moved - seat) * sign <= 0. {
        return Err("the length change must leave a positive shank".into());
    }
    for s in &mut p[start + 1..] {
        s[0] += sign * delta;
    }
    if reversed {
        p.reverse();
    }
    spec.profile = p;
    Ok(Change {
        direction,
        cut,
        kind: "shank",
    })
}
