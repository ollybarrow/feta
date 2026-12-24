//! The shadow for straight insertion is the union of all projected faces.
//! In particular, a slanted component may have two disjoint projected caps.
use super::{Point, Result};
use crate::model::{caps::turn, Mesh};
use i_overlay::{
    core::fill_rule::FillRule,
    float::simplify::SimplifyShape,
    mesh::{
        outline::offset::OutlineOffset,
        style::{LineJoin, OutlineStyle},
    },
};

pub(super) fn triangles(
    mesh: &Mesh,
    [u, v, _]: [usize; 3],
) -> impl Iterator<Item = [Point; 3]> + '_ {
    mesh.indices.chunks_exact(3).map(move |face| {
        [face[0], face[1], face[2]].map(|i| {
            let p = mesh.positions[i as usize];
            [f64::from(p[u]), f64::from(p[v])]
        })
    })
}

pub(super) fn outline(mesh: &Mesh, axes: [usize; 3], gap: f64) -> Result<Vec<Point>> {
    // Bound overlay intersections and the subsequent all-edge verification.
    if mesh.indices.len() / 3 > 1024 {
        return Err("choose a component with at most 1024 triangles".into());
    }
    let mut faces = vec![];
    for [a, b, c] in triangles(mesh, axes) {
        let area = turn(a, b, c);
        // Opposite cap windings must add, not cancel under NonZero.
        if area > 0. {
            faces.push(vec![a, b, c])
        } else if area < 0. {
            faces.push(vec![a, c, b])
        }
    }
    if faces.is_empty() {
        return Err("empty component projection".into());
    }
    let shadow = faces.simplify_shape(FillRule::NonZero);
    let [shape] = shadow.as_slice() else {
        return Err("expected a single connected component silhouette".into());
    };
    // Ignore internal voids: floating islands of panel material cannot be retained.
    let exterior = shape.first().ok_or("empty component silhouette")?;
    if !(3..=512).contains(&exterior.len()) {
        return Err("expected a silhouette with 3 to 512 vertices".into());
    }
    // Round joins subdivide by floor(angle / step). For a chord subtending
    // up to two steps, compensate for the sagitta and allow 1 µm for rounding.
    let step = 0.05_f64;
    let style = OutlineStyle::new(gap / step.cos() + 1e-6).line_join(LineJoin::Round(step));
    let mut expanded = exterior.outline(&style);
    if expanded.len() != 1 || expanded[0].len() != 1 {
        return Err("clearance offset must produce a single simple opening".into());
    }
    let ring = expanded.remove(0).remove(0);
    if !(3..=4096).contains(&ring.len()) {
        return Err("expected an opening with 3 to 4096 vertices".into());
    }
    Ok(ring)
}
