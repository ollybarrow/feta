//! One uniform Euler–Bernoulli element with exact recovery between point loads.
//! Use r = x/L, u = v EI/L³, so all degrees of freedom and forces are scaled
//! to newtons. The same solution serves every homogeneous material tested.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Support {
    FixedMin,
    FixedMax,
    SimplySupported,
    FixedBoth,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Load {
    at: f64,
    force_n: f64,
}

pub(super) struct Station {
    pub at: f64,
    pub moment: f64, // signed bending moment divided by span
    pub shear: f64,  // larger absolute shear on the two sides
}

#[derive(Default)]
pub(super) struct Response {
    pub reactions: [f64; 4], // transverse force and moment/L at each end
    pub sections: Vec<Station>,
    pub peak_at: f64,
    pub displacement: f64,
    pub max_slope: f64,
}

// Cubic Hermite stiffness and consistent point-load vector for DOFs
// [u(0), u'(0), u(1), u'(1)].
const K: [[f64; 4]; 4] = [
    [12., 6., -12., 6.],
    [6., 4., -6., 2.],
    [-12., -6., 12., -6.],
    [6., 2., -6., 4.],
];

fn end_conditions(support: Support, loads: &[Load]) -> Result<([f64; 4], [f64; 4]), String> {
    let free = match support {
        Support::FixedMin => Some((2, 3)),
        Support::FixedMax => Some((0, 1)),
        Support::SimplySupported => Some((1, 3)),
        Support::FixedBoth => None,
    };
    let mut forces = [0.; 4];
    for &Load { at: r, force_n } in loads {
        if !(0.0..=1.).contains(&r) || !(1e-9..=1e12).contains(&force_n.abs()) {
            return Err("each load needs at in [0,1] and absolute forceN in [1e-9,1e12]".into());
        }
        if (r == 0. && free != Some((0, 1))) || (r == 1. && free != Some((2, 3))) {
            return Err("a load at a support has no span to bend, place it inside the span or at a free end".into());
        }
        let left = 1. - r;
        let shape = [
            left * left * (1. + 2. * r),
            left * left * r,
            r * r * (3. - 2. * r),
            -r * r * left,
        ];
        for (p, h) in forces.iter_mut().zip(shape) {
            *p += force_n * h;
        }
    }

    // Each support case leaves either zero or two free coordinates.
    let mut u = [0.; 4];
    if let Some((i, j)) = free {
        let det = K[i][i] * K[j][j] - K[i][j] * K[j][i];
        u[i] = (K[j][j] * forces[i] - K[i][j] * forces[j]) / det;
        u[j] = (K[i][i] * forces[j] - K[j][i] * forces[i]) / det;
    }
    let mut reactions = [0.; 4];
    for (i, row) in K.iter().enumerate() {
        if free.is_some_and(|(a, b)| i == a || i == b) {
            continue;
        }
        reactions[i] = row.iter().zip(u).map(|(k, q)| k * q).sum::<f64>() - forces[i];
    }
    Ok((u, reactions))
}

#[derive(Default)]
struct Field {
    at: f64,
    u: f64,
    slope: f64,
    moment: f64,
    shear: f64,
}

impl Field {
    fn evaluate(&self, t: f64) -> (f64, f64) {
        let u = self.u + t * (self.slope + t * (self.moment / 2. + t * self.shear / 6.));
        let slope = self.slope + t * (self.moment + t * self.shear / 2.);
        (u, slope)
    }

    // The nodal interpolation alone misses deflections between fixed ends.
    // Integrate u'''=V exactly on each unloaded interval and check stationary
    // points of displacement and rotation, including interior peaks.
    fn advance(&mut self, to: f64, result: &mut Response) {
        let h = to - self.at;
        let mut inspect = |t: f64| {
            if (0.0..=h).contains(&t) {
                let (u, slope) = self.evaluate(t);
                if u.abs() > result.displacement.abs() {
                    result.peak_at = self.at + t;
                    result.displacement = u;
                }
                result.max_slope = result.max_slope.max(slope.abs());
            }
        };
        inspect(0.);
        inspect(h);
        if self.shear != 0. {
            inspect(-self.moment / self.shear);
            let disc = self.moment * self.moment - 2. * self.shear * self.slope;
            if disc >= 0. {
                let q = -self.moment - disc.sqrt().copysign(self.moment);
                inspect(q / self.shear);
                if q != 0. {
                    inspect(2. * self.slope / q);
                }
            }
        } else if self.moment != 0. {
            inspect(-self.slope / self.moment);
        }
        (self.u, self.slope) = self.evaluate(h);
        self.moment += h * self.shear;
        self.at = to;
    }
}

pub(super) fn solve(support: Support, loads: &[Load]) -> Result<Response, String> {
    if !(1..=16).contains(&loads.len()) {
        return Err("supply 1 to 16 transverse point loads".into());
    }
    let mut loads = loads.to_vec();
    loads.sort_by(|a, b| a.at.total_cmp(&b.at));
    let (u, reactions) = end_conditions(support, &loads)?;
    let mut result = Response {
        reactions,
        ..Response::default()
    };
    let mut field = Field {
        u: u[0],
        slope: u[1],
        moment: -reactions[1],
        shear: reactions[0],
        at: 0.,
    };
    let mut iter = loads.iter().peekable();
    loop {
        let before = field.shear;
        while iter.peek().is_some_and(|load| load.at == field.at) {
            field.shear += iter.next().unwrap().force_n;
        }
        result.sections.push(Station {
            at: field.at,
            moment: field.moment,
            shear: before.abs().max(field.shear.abs()),
        });
        if field.at == 1. {
            break;
        }
        let to = iter.peek().map_or(1., |load| load.at);
        if to - field.at < 1e-5 {
            return Err(
                "combine loads at one station or separate stations by at least 1e-5 of the span"
                    .into(),
            );
        }
        field.advance(to, &mut result);
    }
    let scale: f64 = loads.iter().map(|l| l.force_n.abs()).sum();
    // Cross-check equilibrium and compatibility at the far end; near-perfect
    // cancellation otherwise risks reporting a noise-dominated safety factor.
    let error = (field.u - u[2])
        .abs()
        .max((field.slope - u[3]).abs())
        .max((field.moment - reactions[3]).abs())
        .max((field.shear + reactions[2]).abs());
    if error > scale * 1e-10 || result.displacement.abs() < scale * 1e-13 {
        return Err("loads cancel or the displacement is numerically unresolved, combine opposing loads and check the support positions".into());
    }
    Ok(result)
}
