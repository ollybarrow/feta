//! A straight pull sweeps an axis-aligned prism. Include every triangle
//! whose depth interval overlaps the stroke, even a partially clipped face.
use super::{Bounds, Design, Mesh, Result};
use crate::operations::modelling::projection::travel_radius;

fn envelope(meshes: &[&Mesh], names: &[&str]) -> Result<Bounds> {
    let group: Vec<_> = meshes
        .iter()
        .filter(|m| names.contains(&m.name.as_str()))
        .collect();
    if group.len() != names.len() {
        return Err("missing part in service group".into());
    }
    Ok(Bounds::of(group.into_iter().flat_map(|m| {
        m.indices
            .iter()
            .map(|&i| m.positions[i as usize].map(f64::from))
    })))
}

fn stroke(mut bounds: Bounds, k: usize, distance: f64) -> Bounds {
    bounds.low[k] += distance.min(0.);
    bounds.high[k] += distance.max(0.);
    bounds
}

fn gap(mesh: &Mesh, path: Bounds, axes: [usize; 3]) -> f64 {
    let [u, v, k] = axes;
    let (lo, hi) = (path.low, path.high);
    let (mut a, mut b) = (lo, hi);
    a[u] = hi[u];
    b[u] = lo[u];
    let corners = [lo, a, hi, b];
    // The boundary test below would miss a projected triangle wholly
    // inside the rectangle, for example a small central post.
    for tri in mesh.indices.as_chunks::<3>().0 {
        let points = tri.map(|i| mesh.positions[i as usize].map(f64::from));
        if points.iter().all(|p| p[k] < lo[k]) || points.iter().all(|p| p[k] > hi[k]) {
            continue;
        }
        if points
            .iter()
            .any(|p| (lo[u]..=hi[u]).contains(&p[u]) && (lo[v]..=hi[v]).contains(&p[v]))
        {
            return 0.;
        }
    }
    (0..4)
        .map(|i| travel_radius(mesh, corners[i], corners[(i + 1) % 4], axes, [lo[k], hi[k]]))
        .fold(f64::INFINITY, f64::min)
}

pub(super) fn measure(
    meshes: &[&Mesh],
    d: &Design,
    panel: &str,
    cover: &str,
    moving: &[&str],
    bolts: &[&str],
) -> Result<f64> {
    let k = d.axes[2];
    let group = stroke(envelope(meshes, moving)?, k, d.axis[k] * d.lift);
    // Include the heads beyond the outside of the lid. The shanks
    // retract inside the coaxial bores checked by the hardware fitter.
    let lid = stroke(
        envelope(meshes, &[cover])?,
        k,
        d.axis[k] * (d.withdrawal + super::HEAD_MM / 1000.),
    );
    let mut best = f64::INFINITY;
    for mesh in meshes {
        let name = mesh.name.as_str();
        if moving.contains(&name) || name == cover || bolts.contains(&name) {
            continue;
        }
        let clearance = gap(mesh, group, d.axes);
        if clearance < d.gap {
            return Err(format!(
                "service path blocked by {name:?}, side clearance {:.4} mm",
                clearance * 1000.
            )
            .into());
        }
        if name == panel && clearance > d.gap + 0.00005 {
            return Err("unexpected access opening clearance".into());
        }
        best = best.min(clearance);
        if name != panel && gap(mesh, lid, d.axes) <= 0. {
            return Err(format!("cover withdrawal blocked by {name:?}").into());
        }
    }
    if !best.is_finite() {
        return Err("missing access opening".into());
    }
    Ok(best * 1000.)
}
