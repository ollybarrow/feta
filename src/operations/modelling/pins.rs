use super::{Part, Result};
use crate::model::{math::V, Contour, Plane, ProfileExtrusion, Shape};

pub(super) struct Pin {
    pub plane: Plane,
    pub center: V,
    pub radius: f64,
    pub span: [f64; 2],
}

pub(super) fn pin(part: &Part) -> Result<Pin> {
    if let Shape::ProfileExtrusion(ProfileExtrusion {
        plane,
        origin,
        distance,
        profile: Contour::Circle { center, radius },
        holes,
        ..
    }) = &part.shape
    {
        if holes.is_empty() {
            let [u, v, k] = plane.axes();
            let mut p = *origin;
            p[u] += center[0];
            p[v] += center[1];
            let end = p[k] + distance;
            return Ok(Pin {
                plane: *plane,
                center: p,
                radius: *radius,
                span: [p[k].min(end), p[k].max(end)],
            });
        }
    }
    Err(format!(
        "{:?} must be a solid circular pin made with profile_extrusion",
        part.name
    )
    .into())
}
