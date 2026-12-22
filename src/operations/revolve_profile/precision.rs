//! Split the requested linear deflection between independently sampled
//! meridian arcs, regular rings and conversion of world coordinates to f32.
use super::{Fault, P};
use std::f64::consts::{FRAC_PI_2, TAU};

pub(super) struct Budget {
    pub segments: usize,
    pub ring: f64,
    pub arc: f64,
    pub rounding: f64,
}

// R(1 - cos(theta / 2)), evaluated without cancellation at small steps.
fn gap(r: f64, angle: f64) -> f64 {
    2. * r * (angle / 4.).sin().powi(2)
}

fn step(r: f64, tolerance: f64) -> f64 {
    (4. * (tolerance / (2. * r)).sqrt().min(1.).asin()).min(FRAC_PI_2)
}

impl Budget {
    pub fn new(p: &[P], radii: &[f64], origin: [f64; 3], tolerance: f64) -> Result<Self, Fault> {
        let extent = p.iter().map(|[z, r]| z.hypot(*r)).fold(0., f64::max);
        let world = extent + origin.into_iter().map(f64::abs).fold(0., f64::max);
        let radius = p.iter().map(|p| p[1]).fold(0., f64::max);
        let fillet = radii.iter().copied().fold(0., f64::max);
        // Each circular trim stays in the triangle of its three input points.
        // sqrt(3) half-ulp coordinate errors fit in one epsilon of the extent.
        let rounding = world * f32::EPSILON as f64 + (world + fillet) * 1e-12;
        let available = tolerance - rounding;
        if available <= 0. {
            return Err(
                "tolerance_mm too small at this position, move closer to the origin".into(),
            );
        }
        let target = if fillet > 0. {
            available * 0.6
        } else {
            available
        };
        // Multiples of four sample both diameters for axis-aligned lathes.
        let sides = (TAU / step(radius, target)).ceil().clamp(12., 256.) as usize;
        let segments = sides.next_multiple_of(4);
        let ring = gap(radius, TAU / segments as f64);
        if ring > available || (fillet > 0. && ring >= available) {
            return Err(format!("256 lathe segments cannot meet tolerance_mm. Ring and rounding need at least {:.9} mm",gap(radius,TAU/256.) + rounding).into());
        }
        Ok(Self {
            segments,
            ring,
            arc: available - ring,
            rounding,
        })
    }

    pub fn sample(&self, radius: f64, sweep: f64) -> Result<(usize, f64), Fault> {
        let n = (sweep.abs() / step(radius, self.arc)).ceil().max(1.);
        if n > 1024. {
            return Err("fillet exceeds 1024 profile points, increase tolerance_mm".into());
        }
        Ok((n as usize, gap(radius, sweep / n)))
    }
}
