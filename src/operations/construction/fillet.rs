//! Common tangent construction for planar tools and turned solids.
use super::{vector2::*, Fault, EPS};

pub(in crate::operations) struct Fillet {
    pub start: P,
    pub end: P,
    pub center: P,
    pub trim: f64,
    pub sweep_deg: f64,
}

impl Fillet {
    pub fn new(start: P, corner: P, end: P, r: f64) -> Result<Self, Fault> {
        let (a, b) = (sub(start, corner), sub(end, corner));
        let (u, v) = (unit(a)?, unit(b)?);
        let turn = cross(u, v);
        if turn.abs() <= EPS {
            return Err("fillet requires a noncollinear corner".into());
        }
        let angle = turn.abs().atan2(dot(u, v));
        let trim = r / (angle * 0.5).tan();
        if trim > length(a).min(length(b)) + EPS {
            return Err("radius exceeds available segment length".into());
        }
        let from = add(corner, scale(u, trim));
        let center = add(from, scale(left(u), turn.signum() * r));
        Ok(Self {
            start: from,
            end: add(corner, scale(v, trim)),
            center,
            trim,
            sweep_deg: -turn.signum() * (180. - angle.to_degrees()),
        })
    }
}
