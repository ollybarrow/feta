use super::{arg, positive, projection, Part, Result, Shape, Value, V};
use crate::model::{Contour, Lathe, Plane, ProfileExtrusion};
use std::f64::consts::TAU;

pub(super) struct Pattern {
    pub plane: Plane,
    pub axis: V,
    pub seats: Vec<V>,
    pub grip: f64,
    nut_seat: f64,
    pub length: f64,
    pub clearance: f64,
    pub shaft: f64,
    pub head: f64,
    pub height: f64,
    pub corner: f64,
    pub thickness: f64,
}

fn panel(part: &Part) -> Result<&ProfileExtrusion> {
    match &part.shape {
        Shape::ProfileExtrusion(s) => Ok(s),
        _ => Err(format!("expected a profile extrusion for {:?}", part.name).into()),
    }
}

// Check the entire bearing disk, including the nut's corners, against
// the sampled outside edge and every other cut, including noncircles.
fn seats(panel: &ProfileExtrusion, disk: f64, bearing: f64, first: usize) -> Result<Vec<V>> {
    let rings = panel.rings()?;
    let [u, v, _] = panel.plane.axes();
    let mut seats = Vec::new();
    for (i, hole) in panel.holes.iter().enumerate().skip(first) {
        let Contour::Circle {
            center: [x, y],
            radius,
        } = hole
        else {
            continue;
        };
        let mut p = panel.origin;
        p[u] += x;
        p[v] += y;
        if *radius >= bearing {
            return Err("opening too wide to support fastener".into());
        }
        for (j, ring) in rings.iter().enumerate() {
            if i + 1 == j {
                continue;
            }
            let rel = |q: [f64; 2]| [q[0] - p[u], q[1] - p[v]];
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if projection::edge_squared(rel(*a), rel(*b)) < disk * disk {
                    return Err("fastener overhangs the panel or a neighbouring opening".into());
                }
            }
        }
        seats.push(p);
    }
    Ok(seats)
}

fn stock(args: &Value, required: f64) -> Result<f64> {
    let lengths: Vec<f64> = arg(args, "stockLengthsMm")?;
    if !(1..=64).contains(&lengths.len()) || lengths.iter().any(|x| *x <= 0.) {
        return Err("expected 1 to 64 positive stock lengths".into());
    }
    lengths
        .into_iter()
        .map(|l| l / 1000.)
        .filter(|l| *l + 1e-12 >= required)
        .min_by(f64::total_cmp)
        .ok_or_else(|| format!("stock must reach {:.6} mm under the head", required * 1000.).into())
}

impl Pattern {
    pub fn new(parts: [&Part; 2], args: &Value, rear_start: usize) -> Result<Self> {
        let (a, b) = (panel(parts[0])?, panel(parts[1])?);
        let plane = a.plane;
        let [u, v, k] = plane.axes();
        let direction = b.origin[k] - a.origin[k] + (b.distance - a.distance) * 0.5;
        let half = (a.distance.abs() + b.distance.abs()) * 0.5;
        if plane != b.plane || direction.abs() + 1e-12 < half {
            return Err("panels must be parallel without axial overlap".into());
        }
        let mut axis = [0.; 3];
        axis[k] = direction.signum();
        let start = a.origin[k] + (a.distance - axis[k] * a.distance.abs()) * 0.5;
        // Keep the back seat bit-for-bit stable under front-panel edits.
        // Adding the grip to the front seat can perturb a locked nut.
        let nut_seat = b.origin[k] + (b.distance + axis[k] * b.distance.abs()) * 0.5;
        let grip = (nut_seat - start).abs();
        let mm = |key| positive(arg(args, key)?).map(|x| x / 1000.);
        let shaft = mm("diameterMm")? * 0.5;
        let head = mm("headDiameterMm")? * 0.5;
        let flat = mm("nutAcrossFlatsMm")? * 0.5;
        let corner = flat * 2. / 3_f64.sqrt();
        let thickness = mm("nutHeightMm")?;
        let protrusion = arg::<f64>(args, "minProtrusionMm")? / 1000.;
        let clearance = arg::<f64>(args, "minClearanceMm")? / 1000.;
        if clearance < 0. || protrusion < 0. || flat <= shaft + 0.00005 || head <= shaft {
            return Err("invalid allowance, head or nut dimensions".into());
        }
        let length = stock(args, grip + thickness + protrusion)?;
        let mut front = seats(a, head, head, 0)?;
        let mut rear = seats(b, corner, flat, rear_start)?;
        if !(1..=16).contains(&front.len()) || front.len() != rear.len() {
            return Err("expected 1 to 16 matching circular bores per panel".into());
        }
        let dist = |a: V, b: V| (a[u] - b[u]).hypot(a[v] - b[v]);
        for i in 0..front.len() {
            front[i][k] = start;
            let found = rear
                .iter()
                .position(|&p| dist(front[i], p) <= 1e-9)
                .ok_or("bore axes must match across panels")?;
            rear.swap_remove(found);
            if front[..i]
                .iter()
                .any(|&p| dist(front[i], p) <= 2. * head.max(corner))
            {
                return Err("adjacent fastener envelopes overlap".into());
            }
        }
        Ok(Self {
            plane,
            axis,
            seats: front,
            grip,
            nut_seat,
            length,
            clearance,
            shaft,
            head,
            height: mm("headHeightMm")?,
            corner,
            thickness,
        })
    }

    pub fn bolt(&self, origin: V) -> Shape {
        Shape::Lathe(Lathe {
            origin,
            axis: self.axis,
            segments: 96,
            closed: false,
            profile: vec![
                [-self.height, 0.],
                [-self.height, self.head],
                [0., self.head],
                [0., self.shaft],
                [self.length, self.shaft],
                [self.length, 0.],
            ],
        })
    }

    pub fn nut(&self, mut origin: V) -> Shape {
        let k = self.plane.axes()[2];
        origin[k] = self.nut_seat;
        let points = (0..6)
            .map(|i| {
                let (s, c) = (TAU * i as f64 / 6.).sin_cos();
                [self.corner * c, self.corner * s]
            })
            .collect();
        Shape::ProfileExtrusion(ProfileExtrusion {
            origin,
            plane: self.plane,
            distance: self.axis[k] * self.thickness,
            tolerance: 0.000005,
            profile: Contour::Polygon { points },
            holes: vec![Contour::Circle {
                center: [0., 0.],
                radius: self.shaft + 0.00005,
            }],
        })
    }
}
