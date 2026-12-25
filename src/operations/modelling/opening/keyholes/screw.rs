use super::{arg, positive, Result, Value, V};
use crate::{
    model::{Contour, Part, ProfileExtrusion, Shape},
    operations::profiles,
};

#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub drop: f64,
    pub gap: f64,
}
impl Fit {
    pub fn parse(args: &Value) -> Result<Self> {
        let drop = positive(arg::<f64>(args, "dropMm")? / 1000.)?;
        let mm: f64 = arg(args, "clearanceMm")?;
        if !(0.01..=5.).contains(&mm) {
            return Err("clearanceMm must be 0.01 to 5 mm".into());
        }
        Ok(Self {
            drop,
            gap: mm / 1000.,
        })
    }
}

pub(super) struct Screw {
    pub name: String,
    origin: V,
    pub k: usize,
    // Outward direction from wall to head. Distances along this direction
    // increase towards the viewer on either mounting face.
    pub sign: f64,
    pub tip: f64,
    pub top: f64,
    pub head: f64,
    pub shaft: f64,
    pub allowance: f64,
}

impl Screw {
    pub fn read(part: &Part, packed: &super::Mesh) -> Result<Self> {
        let error = || {
            format!(
                "{:?} must be a stepped round-head screw with a horizontal axis",
                part.name
            )
        };
        let Shape::Lathe(spec) = &part.shape else {
            return Err(error().into());
        };
        let &[a, b, c, d, e, f] = spec.profile.as_slice() else {
            return Err(error().into());
        };
        let k = if spec.axis[0] != 0. { 0 } else { 2 };
        let (head, shaft) = (b[1], d[1]);
        if spec.closed
            || spec.segments < 32
            || spec.axis[1] != 0.
            || spec.axis[2 - k] != 0.
            || spec.axis[k] == 0.
            || a != [b[0], 0.]
            || c != [d[0], head]
            || e != [f[0], shaft]
            || f[1] != 0.
            || head <= shaft
            || shaft <= 0.
            || a[0] >= c[0]
            || d[0] >= f[0]
        {
            return Err(error().into());
        }
        let sign = -spec.axis[k].signum();
        let axial = spec.origin[k] * sign;
        let mut screw = Self {
            allowance: 0.00001,
            name: part.name.clone(),
            origin: spec.origin,
            k,
            sign,
            tip: axial - f[0],
            top: axial - a[0],
            head,
            shaft,
        };
        // Reserve 5 microns for chords and half a micron for rounding
        // beyond any radial growth measured on the locked Packed screw.
        let actual = super::check::envelope(&screw, packed);
        let growth = (actual.head - head).max(actual.shaft - shaft);
        screw.allowance = screw.allowance.max(growth + 0.0000055);
        Ok(screw)
    }
    pub fn center(&self, mid: f64) -> V {
        let mut p = self.origin;
        p[self.k] = mid;
        p
    }
    fn contour(&self, spec: &ProfileExtrusion, fit: Fit) -> Result<Contour> {
        if fit.drop + 1e-12 < 2. * (self.head + fit.gap) + 0.0001 {
            return Err(format!(
                "drop too short to separate head and seat for {:?}",
                self.name
            )
            .into());
        }
        // Keep the stock 5 degree chords or refine to 5 micron sagitta.
        let r = self.head + fit.gap + self.allowance;
        let w = self.shaft + fit.gap + self.allowance;
        let steps = (std::f64::consts::PI / (1. - 0.000005 / r).acos())
            .ceil()
            .max(72.);
        if steps > 1024. {
            return Err("screw head exceeds sketch resolution budget".into());
        }
        let h = 2 - self.k;
        let x = self.origin[h] - spec.origin[h];
        let y = self.origin[1] - spec.origin[1] - fit.drop;
        let points = profiles::keyhole(r, w, fit.drop, steps)
            .into_iter()
            .map(|[u, v]| {
                if self.k == 2 {
                    [x + u, y + v]
                } else {
                    [y + v, x - u]
                }
            })
            .collect();
        Ok(Contour::Polygon { points })
    }

    pub fn cut(&self, spec: &mut ProfileExtrusion, fit: Fit, previous: Option<Fit>) -> Result<()> {
        let next = self.contour(spec, fit)?;
        if let Some(before) = previous {
            let old = self.contour(spec, before)?;
            let hole = spec
                .holes
                .iter_mut()
                .find(|p| same_cut(p, &old))
                .ok_or_else(|| format!("missing or edited previous keyhole for {:?}", self.name))?;
            *hole = next;
        } else {
            spec.holes.push(next);
        }
        Ok(())
    }
}

// Permit JSON and unit round trips, never replace by proximity or index.
fn same_cut(a: &Contour, b: &Contour) -> bool {
    let (Contour::Polygon { points: left }, Contour::Polygon { points: right }) = (a, b) else {
        return false;
    };
    left.len() == right.len()
        && left
            .iter()
            .flatten()
            .zip(right.iter().flatten())
            .all(|(x, y)| (x - y).abs() <= 1e-12)
}
