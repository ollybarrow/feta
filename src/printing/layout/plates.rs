//! Choose each part's build direction before nesting. Packing can turn
//! the footprint in the bed plane without changing the chosen base.
use super::{finish, orientation, pack, Mesh, Pose, Settings, Value, V};
use crate::{operations::Fault, printing::plate};

type Tray = Vec<(usize, Pose, V)>;

fn partition(
    groups: &[Vec<Pose>],
    opts: &Settings,
    tol: f64,
    mode: pack::Mode,
    limit: usize,
) -> Option<Vec<Tray>> {
    let mut remaining: Vec<usize> = (0..groups.len()).collect();
    let mut trays = Vec::new();
    while !remaining.is_empty() {
        if trays.len() == limit {
            return None;
        }
        let next: Vec<_> = remaining.iter().map(|&i| groups[i].clone()).collect();
        let mut tray = pack::attempt(&next, opts, tol, mode, true)?;
        if tray.is_empty() {
            return None;
        }
        // The packing order is a heuristic. Restore stable scene order
        // inside each tray, with original mesh indices across all trays.
        for (index, _, _) in &mut tray {
            *index = std::mem::replace(&mut remaining[*index], usize::MAX);
        }
        remaining.retain(|&i| i != usize::MAX);
        trays.push(tray);
    }
    Some(trays)
}

pub(crate) fn arrange_set(
    meshes: &[&Mesh],
    bed_mm: V,
    margin_mm: f64,
    gap_mm: f64,
    limit: usize,
    first: Option<super::first::FirstLayer>,
) -> Result<Vec<(Vec<Mesh>, Value)>, Fault> {
    let opts = Settings {
        bed_mm,
        margin_mm,
        gap_mm,
        separate: true,
        orientation: "auto".into(),
        ..Settings::default()
    };
    opts.validate()?;
    plate::validate(meshes)?;
    if margin_mm * 2. >= bed_mm[0].min(bed_mm[1]) {
        return Err("print margin leaves no usable bed area".into());
    }
    let tol = bed_mm.into_iter().fold(0., f64::max) * f64::from(f32::EPSILON);
    let mut groups = Vec::with_capacity(meshes.len());
    for &mesh in meshes {
        if let Some(layer) = first {
            groups.push(layer.poses(mesh, &opts, tol)?);
            continue;
        }
        let mut choices = orientation::poses(&[mesh], &opts, tol)?;
        let up = choices
            .iter()
            .find(|p| p.contact > 1e-8)
            .ok_or_else(|| {
                format!(
                    "{:?} has no flat bed contact in a fitting orientation",
                    mesh.name
                )
            })?
            .up;
        choices.retain(|p| p.up == up);
        groups.push(choices);
    }
    let trays = [pack::Mode::Rotate, pack::Mode::Longest]
        .into_iter()
        .filter_map(|mode| partition(&groups, &opts, tol, mode, limit))
        .min_by_key(Vec::len)
        .ok_or_else(|| {
            format!("could not arrange the selected parts on {limit} plates at full scale")
        })?;
    trays
        .into_iter()
        .map(|tray| {
            let (parts, placed): (Vec<_>, Vec<_>) = tray
                .into_iter()
                .map(|(i, p, at)| (meshes[i], (p, at)))
                .unzip();
            let (parts, mut layout) = finish(&parts, &opts, &opts, tol, placed.clone())?;
            for (i, (pose, at)) in placed.into_iter().enumerate() {
                pose.record(at, &mut layout["placements"][i]);
            }
            Ok((parts, layout))
        })
        .collect()
}
