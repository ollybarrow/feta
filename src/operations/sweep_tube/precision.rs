use super::{Fault, V};
use std::f64::consts::{PI, TAU};

pub(super) struct Budget {
    pub sides: usize,
    pub rounding: f64,
    pub outer: f64,
    step: f64,
    bend: f64,
}

// On a bend, X(t,p) is a torus patch with bend angle t and ring angle p.
// Its second partials have norms <= R+r, r and r (mixed). Taylor expansion
// around a barycentric point cancels first derivatives. Each variance is
// <= step²/4, so the interpolation error including covariance is at most
// (sqrt(R+r)*dt + sqrt(r)*dp)²/8. Share this budget between both directions.
// Straight walls and flat rims only need the circular polygon deflection.
impl Budget {
    pub fn new(points: &[V], radii: &[f64], outer: f64, tolerance: f64) -> Result<Self, Fault> {
        let world = points.iter().flatten().map(|v| v.abs()).fold(0., f64::max) + outer;
        let radius = radii.iter().copied().fold(0., f64::max);
        // Each trimmed arc is in its corner triangle. Reserve float32
        // conversion on all three axes plus slack for the f64 construction.
        let rounding = (world * f32::EPSILON as f64).max(f32::from_bits(1) as f64 * 1000.)
            + (world + radius) * 1e-12;
        if rounding >= tolerance {
            return Err(
                "tolerance_mm too small at this position, move closer to the origin".into(),
            );
        }
        let step = (2. * (tolerance - rounding)).sqrt();
        let ring_step = if radii.is_empty() { 2. * step } else { step };
        let n = (TAU * outer.sqrt() / ring_step).ceil();
        if n > 512. {
            return Err("tube needs over 512 sides, increase tolerance_mm".into());
        }
        let sides = (n.max(24.) as usize).next_multiple_of(4);
        Ok(Self {
            sides,
            rounding,
            outer,
            step,
            bend: 0.,
        })
    }

    pub fn chords(&mut self, radius: f64, angle: f64) -> Result<usize, Fault> {
        let scale = (radius + self.outer).sqrt();
        let count = (angle / (self.step / scale).min(PI / 12.)).ceil();
        if count > 1024. {
            return Err("bend needs over 1024 chords, increase tolerance_mm".into());
        }
        self.bend = self.bend.max(scale * angle / count);
        Ok(count as usize)
    }

    pub fn bound(&self) -> f64 {
        let ring = self.outer.sqrt() * TAU / self.sides as f64;
        (ring + self.bend).powi(2) / 8. + self.rounding
    }
}
