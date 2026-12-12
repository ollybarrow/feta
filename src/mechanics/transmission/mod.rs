//! Recover spur-gear and open-loop constraints from static indexed meshes. The smaller member
//! is a deterministic input convention. Power flow cannot be seen in a mesh.
mod belt;
mod profile;
#[cfg(test)]
mod tests;

use crate::model::{
    math::{dot, scale, sub, unit, V},
    Mesh,
};
use profile::Gear;

#[derive(Debug, Clone)]
pub struct Rotor {
    pub center: V,
    pub axis: V,
    pub teeth: usize,
    /// Pitch radius fitted from tooth geometry and, for gears, axis spacing.
    pub radius: f64,
    /// Index of the toothed wheel followed by compatible shafts.
    pub members: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Drive {
    pub driver: Rotor,
    pub driven: Rotor,
    /// Signed angular displacement of the output per degree of input.
    pub ratio: f64,
    pub kind: String,
    /// A belt-shaped carrier following both tangent runs and end wraps.
    pub carrier: Vec<usize>,
    pub confidence: f64,
}

fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}

impl Gear {
    fn shaft(&self, axis: V, mesh: &Mesh) -> bool {
        if mesh.positions.len() < 12 {
            return false;
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut rim = 0.0_f64;
        let mut balance = [0.; 3];
        for p in &mesh.positions {
            let d = sub(p.map(f64::from), self.center);
            let t = dot(axis, d);
            let radial = sub(d, scale(axis, t));
            rim = rim.max(length(radial));
            if rim > 0.4 * self.root {
                return false;
            }
            lo = lo.min(t);
            hi = hi.max(t);
            balance = crate::model::math::add(balance, radial);
        }
        // A separate coaxial shaft spans the body. A nearby off-centre
        // bolt, thin face detail or end cap must not be swept into it.
        rim > 0.0
            && lo <= -0.35 * self.width
            && hi >= 0.35 * self.width
            && length(balance) < 0.12 * rim * mesh.positions.len() as f64
    }
    fn rotor(&self, axis: V, scale: f64, meshes: &[Mesh]) -> Rotor {
        let mut members = vec![self.index];
        for (id, m) in meshes.iter().enumerate() {
            if id != self.index && self.shaft(axis, m) {
                members.push(id);
            }
        }
        Rotor {
            center: self.center,
            axis,
            teeth: self.teeth,
            radius: self.teeth as f64 * scale,
            members,
        }
    }
}

fn pair(a: &Gear, b: &Gear, meshes: &[Mesh]) -> Option<Drive> {
    let parallel = dot(a.axis, b.axis);
    if parallel.abs() < 0.9998 {
        return None;
    }
    let axis = unit(crate::model::math::add(
        a.axis,
        scale(b.axis, parallel.signum()),
    ))?;
    let offset = sub(b.center, a.center);
    let axial = dot(offset, axis);
    if axial.abs() >= 0.5 * (a.width + b.width) - 0.2 * a.width.min(b.width) {
        return None;
    }
    let distance = length(sub(offset, scale(axis, axial)));
    let depth = (a.tip - a.root).min(b.tip - b.root);
    let engagement = (a.tip + b.tip - distance) / depth;
    if engagement < 0. {
        return belt::fit(a, b, axis, distance, meshes);
    }
    // Tip circles must overlap significantly but the teeth cannot pass
    // through the other wheel's root circle. Both pitch estimates must fit.
    if !(0.4..=1.12).contains(&engagement) {
        return None;
    }
    let pitch_unit = distance / (a.teeth + b.teeth) as f64;
    let error =
        |g: &Gear| (pitch_unit * g.teeth as f64 - (g.root + g.tip) * 0.5).abs() / (g.tip - g.root);
    let mismatch = error(a).max(error(b));
    if mismatch > 0.23 {
        return None;
    }
    Some(Drive {
        driver: a.rotor(axis, pitch_unit, meshes),
        driven: b.rotor(axis, pitch_unit, meshes),
        ratio: -(a.teeth as f64) / b.teeth as f64,
        kind: "spur".into(),
        carrier: vec![],
        confidence: 0.98 - 0.4 * mismatch - 0.1 * (engagement - 0.9).abs(),
    })
}

/// Return one coupling per adjacent pair. An isolated toothed rotor, plain
/// circular disks and separated gears without a matching belt imply no drive.
pub fn detect(meshes: &[Mesh]) -> Vec<Drive> {
    let mut gears: Vec<_> = meshes
        .iter()
        .enumerate()
        .filter_map(|(i, m)| profile::fit(i, m))
        .collect();
    gears.sort_by(|a, b| {
        a.teeth
            .cmp(&b.teeth)
            .then_with(|| a.center.partial_cmp(&b.center).unwrap())
    });
    let mut drives = vec![];
    for (i, a) in gears.iter().enumerate() {
        for b in &gears[i + 1..] {
            if let Some(d) = pair(a, b, meshes) {
                drives.push(d);
            }
        }
    }
    drives
}
