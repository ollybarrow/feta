//! Build independent meshopt delivery levels from one native scene.
mod adaptive;
mod bake;
mod cli;
mod features;
mod patches;
mod retopo;
mod rings;
mod search;
mod stations;

use crate::model::{Mesh, Scene, Shape};
pub(crate) use cli::from_session;
pub use cli::run;

fn count(m: &Mesh) -> usize {
    m.indices.len() / 3
}

fn bake_selected(high: &[&Mesh], low: &mut [Mesh], resolution: usize) -> Vec<String> {
    if resolution == 0 {
        return vec![];
    }
    let mut order: Vec<_> = low
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            if m.surface.textures()[2].is_some()
                || m.surface.opacity != 1.0
                || m.texcoords.is_empty()
                || count(m) >= count(high[i])
            {
                return None;
            }
            let score = (count(high[i]) - count(m)) as f64 / (m.positions.len() as f64).sqrt();
            Some((i, score))
        })
        .collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut baked = Vec::new();
    for (i, _) in order {
        if baked.len() == 4 {
            break;
        }
        if bake::transfer(high[i], &mut low[i], resolution) {
            baked.push(low[i].name.clone());
        }
    }
    baked
}

fn axial(l: &crate::model::Lathe) -> f64 {
    let x = l.profile.iter().map(|p| p[0]);
    let r = l.profile.iter().map(|p| p[1]).fold(0., f64::max);
    (x.clone().fold(f64::MIN, f64::max) - x.fold(f64::MAX, f64::min)) / r
}

fn generate(scene: &Scene, high: &[&Mesh], tol: f32, ratio: f32, err: f32) -> Vec<Mesh> {
    let mut low = Vec::new();
    let features = features::classify(scene, high);
    let span = features::size(high);
    // Large annuli frequently seat other parts. Keep their bore and outer
    // arc stable across levels even as small secondary features simplify.
    let seat = if high.len() > 1 {
        tol.min(span * 0.001)
    } else {
        tol
    };
    for ((part, source), f) in scene.parts.iter().zip(high).zip(features) {
        if matches!(part.shape, Shape::ProfileExtrusion(_)) {
            // A generic edge contraction can close a through hole.
            low.push((*source).clone());
            continue;
        }
        if matches!(part.shape, Shape::RadialPattern(_)) {
            if let Some(patch) = patches::sample(source, tol) {
                low.push(patch);
                continue;
            }
        }
        if matches!(part.shape, Shape::Mesh(_) | Shape::MeshBuffer(_)) {
            if let Some(ring) = rings::sample(source, tol) {
                low.push(ring);
                continue;
            }
        }
        // Each class gets a chord tolerance, maximum contraction error,
        // and fraction of faces to aim for after analytic resampling.
        // Thin sheets and backing surfaces get priority over bulk volume.
        let (chord, limit, weight) = if f.mark {
            (tol, err * 0.015, 0.78)
        } else if f.backing {
            match &part.shape {
                Shape::SectionLoft(_) => (tol * 0.48, err * 0.22, 0.32),
                _ => (tol * 0.14, err * 0.12, 0.75),
            }
        } else {
            match &part.shape {
                Shape::Lathe(l) if axial(l) > 5.0 => (tol, err * 0.23, 1.),
                Shape::Lathe(l) if l.closed && f.span > span * 0.09 => {
                    (seat * 0.7, seat * 0.504, 0.60)
                }
                Shape::Lathe(l) if l.closed && l.profile.len() < 12 && l.segments >= 24 => {
                    (tol * 0.62, err * 0.2, 1.)
                }
                Shape::Lathe(_) if !source.tangents.is_empty() || source.surface.opacity < 1. => {
                    (tol * 0.55, err * 0.42, 0.63)
                }
                Shape::Lathe(_) => (tol, err.min(f.span * 0.021), 0.52),
                Shape::Loft { .. } | Shape::Ellipsoid { .. } => (tol, err, 0.42),
                Shape::SectionLoft(_) if count(source) <= 512 => (tol * 0.4, err * 0.21, 0.48),
                Shape::SectionLoft(_) => (tol, err * 0.65, 0.28),
                Shape::RadialPattern(_) => (tol, err, ratio * 0.45),
                Shape::Mesh(_) | Shape::MeshBuffer(_) if !source.tangents.is_empty() => {
                    (tol, err * 0.11, 0.68)
                }
                Shape::Mesh(_) | Shape::MeshBuffer(_) if source.texcoords.is_empty() => {
                    (tol, err * 0.32, ratio)
                }
                Shape::Mesh(_) | Shape::MeshBuffer(_) if !source.colors.is_empty() => {
                    (tol, err * 0.37, ratio)
                }
                _ => (tol, err.min(f.span * 0.03), ratio),
            }
        };
        let mut mesh = adaptive::sample(part, source, chord);
        let target = (count(&mesh) as f32 * weight) as usize;
        retopo::reduce(&mut mesh, target.max(4), limit);
        low.push(mesh)
    }
    for mesh in &mut low {
        if !mesh.tangents.is_empty() {
            mesh.tangents = crate::model::tangents(mesh);
        }
    }
    low
}
