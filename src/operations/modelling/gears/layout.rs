use super::super::pins::pin;
use super::{arg, Part, Result, Value};
use crate::{
    model::{math::V, Contour, Plane, ProfileExtrusion, Shape},
    operations::profiles::involute,
};
use std::f64::consts::{PI, TAU};

pub(super) struct Pair {
    pub plane: Plane,
    pub center: [V; 2],
    pub teeth: [usize; 2],
    pub phase: [f64; 2],
    pub bore: [f64; 2],
    pub spacing: f64,
    pub module: f64,
    pub backlash: f64,
    pub clearance: f64,
    width: f64,
}

impl Pair {
    pub fn new(pins: [&Part; 2], args: &Value, width_key: &str) -> Result<Self> {
        let (a, b) = (pin(pins[0])?, pin(pins[1])?);
        if a.plane != b.plane {
            return Err("gear pins must have parallel axes".into());
        }
        let [u, v, k] = a.plane.axes();
        let (x, y) = (b.center[u] - a.center[u], b.center[v] - a.center[v]);
        let spacing = x.hypot(y);
        let width = arg::<f64>(args, width_key)? / 1000.;
        let (lo, hi) = (a.span[0].max(b.span[0]), a.span[1].min(b.span[1]));
        if width <= 0. || width > hi - lo + 1e-12 || hi <= lo {
            return Err(format!("{width_key} must fit within the shared pin span").into());
        }
        let mut center = [a.center, b.center];
        for p in &mut center {
            p[k] = (lo + hi) * 0.5;
        }
        let counts: [f64; 2] = [arg(args, "driverTeeth")?, arg(args, "drivenTeeth")?];
        if counts
            .iter()
            .any(|n| !(18.0..=64.).contains(n) || n.fract() != 0.)
        {
            return Err("each gear requires 18 to 64 whole teeth".into());
        }
        let module = 2. * spacing / (counts[0] + counts[1]);
        let clearance: f64 = arg(args, "boreClearanceMm")?;
        let backlash: f64 = arg(args, "backlashMm")?;
        if !(0.01..=5.).contains(&clearance) {
            return Err("boreClearanceMm must be between 0.01 and 5".into());
        }
        if !(0.05..=2.).contains(&backlash) || backlash > module * 500. + 1e-12 {
            return Err(
                "backlashMm must be 0.05 to 2 and at most half the module from pin spacing".into(),
            );
        }
        // Align the first tooth with the centreline and the opposite space
        // with the return direction, irrespective of either tooth count's parity.
        let angle = y.atan2(x);
        Ok(Self {
            plane: a.plane,
            center,
            teeth: counts.map(|n| n as usize),
            phase: [angle, angle + PI + PI / counts[1]],
            // Leave 10 microns for chord error and position quantization.
            bore: [a.radius, b.radius].map(|r| r + (clearance + 0.01) / 1000.),
            spacing,
            module,
            backlash: backlash / 1000.,
            clearance: clearance / 1000.,
            width,
        })
    }

    pub fn turn(&self, i: usize) -> f64 {
        if i == 0 {
            TAU / self.teeth[0] as f64
        } else {
            -TAU / self.teeth[1] as f64
        }
    }

    pub fn shape(&self, i: usize) -> Result<Shape> {
        let mut origin = self.center[i];
        origin[self.plane.axes()[2]] -= self.width / 2.;
        let points = involute::outline(
            self.teeth[i],
            self.module,
            self.bore[i],
            self.phase[i],
            self.backlash,
        )?;
        Ok(Shape::ProfileExtrusion(ProfileExtrusion {
            plane: self.plane,
            origin,
            distance: self.width,
            tolerance: 0.000005,
            profile: Contour::Polygon { points },
            holes: vec![Contour::Circle {
                center: [0.; 2],
                radius: self.bore[i],
            }],
        }))
    }
}
