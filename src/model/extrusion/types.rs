use crate::model::math::{valid_coord, V};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Plane {
    #[default]
    Xy,
    Xz,
    Yz,
}

impl Plane {
    pub(crate) fn axes(self) -> [usize; 3] {
        match self {
            Self::Xy => [0, 1, 2],
            Self::Xz => [0, 2, 1],
            Self::Yz => [1, 2, 0],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Contour {
    Circle {
        #[serde(default)]
        center: P,
        radius: f64,
    },
    Rectangle {
        #[serde(default)]
        center: P,
        size: P,
        #[serde(default)]
        radius: f64,
    },
    Slot {
        #[serde(default)]
        center: P,
        length: f64,
        width: f64,
        #[serde(default)]
        angle_deg: f64,
    },
    Polygon {
        points: Vec<P>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileExtrusion {
    #[serde(default)]
    pub origin: V,
    #[serde(default)]
    pub plane: Plane,
    pub distance: f64,
    pub tolerance: f64,
    pub profile: Contour,
    #[serde(default)]
    pub holes: Vec<Contour>,
}

impl Contour {
    fn lengths(&mut self, patch: Option<&Value>, mut apply: impl FnMut(&mut [f64])) {
        let mut visit = |key: &str, values: &mut [f64]| {
            if patch.is_none_or(|p| p.get(key).is_some()) {
                apply(values);
            }
        };
        match self {
            Self::Circle { center, radius } => {
                visit("center", center);
                visit("radius", std::slice::from_mut(radius));
            }
            Self::Rectangle {
                center,
                size,
                radius,
            } => {
                visit("center", center);
                visit("size", size);
                visit("radius", std::slice::from_mut(radius));
            }
            Self::Slot {
                center,
                length,
                width,
                ..
            } => {
                visit("center", center);
                visit("length", std::slice::from_mut(length));
                visit("width", std::slice::from_mut(width));
            }
            Self::Polygon { points } => visit("points", points.as_flattened_mut()),
        }
    }
}

impl ProfileExtrusion {
    fn local_lengths(&mut self, patch: Option<&Value>, mut apply: impl FnMut(&mut [f64])) {
        let supplied = |key: &str| patch.is_none_or(|p| p.get(key).is_some());
        if supplied("distance") {
            apply(std::slice::from_mut(&mut self.distance));
        }
        if supplied("tolerance") {
            apply(std::slice::from_mut(&mut self.tolerance));
        }
        if supplied("profile") {
            self.profile
                .lengths(patch.and_then(|p| p.get("profile")), &mut apply);
        }
        if supplied("holes") {
            for hole in &mut self.holes {
                hole.lengths(None, &mut apply);
            }
        }
    }

    pub(crate) fn scale_local(&mut self, factor: f64) {
        self.local_lengths(None, |values| {
            for x in values {
                *x *= factor;
            }
        })
    }

    pub(crate) fn scale_lengths(
        &mut self,
        factor: f64,
        patch: Option<&Value>,
    ) -> Result<(), String> {
        let mut valid = true;
        let mut scale = |values: &mut [f64]| {
            for x in values {
                let metres = *x * factor;
                valid &= valid_coord(*x) && (*x == 0. || metres != 0.);
                *x = metres;
            }
        };
        if patch.is_none_or(|p| p.get("origin").is_some()) {
            scale(&mut self.origin);
        }
        self.local_lengths(patch, scale);
        valid
            .then_some(())
            .ok_or_else(|| "dimension outside coordinate bounds".into())
    }

    pub(crate) fn bores(&self) -> impl Iterator<Item = (V, V, f64)> + '_ {
        let [u, v, w] = self.plane.axes();
        self.holes.iter().filter_map(move |h| {
            let Contour::Circle { center, radius } = h else {
                return None;
            };
            let mut position = self.origin;
            position[u] += center[0];
            position[v] += center[1];
            position[w] += self.distance * 0.5;
            let mut axis = [0.; 3];
            axis[w] = self.distance.signum();
            Some((position, axis, radius * 2.))
        })
    }
}
