//! Degrees of freedom and placement deltas in world millimetres.
use crate::model::{
    math::{add, scale, sub, unit, V},
    Mesh, Part, Shape,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub(super) struct Mate {
    pub(super) target: String,
    pub(super) reference: String,
    #[serde(flatten)]
    pub(super) relation: Relation,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Relation {
    Face {
        face: Face,
        against: Face,
        #[serde(default)]
        gap_mm: f64,
    },
    Align {
        axis: Axis,
        #[serde(default)]
        offset_mm: f64,
    },
    Concentric {
        axis: Axis,
    },
    Snap {
        #[serde(default)]
        at_mm: V,
        #[serde(default)]
        reference_at_mm: V,
        #[serde(default)]
        rotation_deg: V,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Deserialize)]
pub(super) enum Face {
    #[serde(rename = "-x")]
    Left,
    #[serde(rename = "+x")]
    Right,
    #[serde(rename = "-y")]
    Bottom,
    #[serde(rename = "+y")]
    Top,
    #[serde(rename = "-z")]
    Back,
    #[serde(rename = "+z")]
    Front,
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    ends: [V; 2],
    // Native turn axis. A sampled odd-sided cylinder's box centre can be
    // several tenths of a millimetre away from its actual centreline.
    lathe: Option<(V, V)>,
}

impl Bounds {
    pub(super) fn of(part: &Part, mesh: &Mesh) -> Self {
        let mut bounds = Self {
            ends: [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]],
            lathe: None,
        };
        for &i in &mesh.indices {
            let point = mesh.positions[i as usize].map(|v| f64::from(v) * 1000.);
            for (k, x) in point.into_iter().enumerate() {
                bounds.ends[0][k] = bounds.ends[0][k].min(x);
                bounds.ends[1][k] = bounds.ends[1][k].max(x);
            }
        }
        if let Shape::Lathe(spec) = &part.shape {
            bounds.lathe = unit(spec.axis).map(|a| (scale(spec.origin, 1000.), a));
        }
        bounds
    }

    pub(super) fn center(self) -> V {
        scale(add(self.ends[0], self.ends[1]), 0.5)
    }

    fn axis(self, i: usize) -> Result<V, String> {
        match self.lathe {
            None => Ok(self.center()),
            Some((p, a)) if a[i].abs() > 1. - 1e-12 => Ok(p),
            _ => {
                Err("concentric requires parallel lathe axes along the selected world axis".into())
            }
        }
    }

    fn extend(mut self, other: Self) -> Self {
        for i in 0..3 {
            self.ends[0][i] = self.ends[0][i].min(other.ends[0][i]);
            self.ends[1][i] = self.ends[1][i].max(other.ends[1][i]);
        }
        self.lathe = None;
        self
    }
}

pub(super) type Measured = BTreeMap<String, Bounds>;

pub(super) fn measure_group(parts: &[String], measured: &Measured) -> Bounds {
    parts[1..]
        .iter()
        .fold(measured[&parts[0]], |bounds, p| bounds.extend(measured[p]))
}

impl Mate {
    pub(super) fn axes(&self) -> [bool; 3] {
        match self.relation {
            Relation::Face { face, .. } => std::array::from_fn(|i| i == face as usize / 2),
            Relation::Align { axis, .. } => std::array::from_fn(|i| i == axis as usize),
            Relation::Concentric { axis } => std::array::from_fn(|i| i != axis as usize),
            Relation::Snap { .. } => [true; 3],
        }
    }

    pub(super) fn translation(&self, measured: &Measured) -> Result<V, String> {
        let a = measured[&self.target];
        let b = measured[&self.reference];
        let mut delta = [0.; 3];
        match self.relation {
            Relation::Face {
                face,
                against,
                gap_mm,
            } => {
                let (f, g) = (face as usize, against as usize);
                if f ^ 1 != g || gap_mm < 0. {
                    return Err("face mate needs opposing normals and a nonnegative gap_mm".into());
                }
                let i = f / 2;
                let sign = if g % 2 == 1 { 1. } else { -1. };
                delta[i] = b.ends[g % 2][i] + sign * gap_mm - a.ends[f % 2][i];
            }
            Relation::Align { axis, offset_mm } => {
                let i = axis as usize;
                delta[i] = b.center()[i] + offset_mm - a.center()[i];
            }
            Relation::Concentric { axis } => {
                let i = axis as usize;
                delta = sub(b.axis(i)?, a.axis(i)?);
                delta[i] = 0.;
            }
            Relation::Snap { .. } => unreachable!("snap uses a full rigid pose"),
        }
        Ok(delta)
    }
}
