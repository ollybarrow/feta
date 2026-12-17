use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub(super) struct Spec {
    pub(super) id: String,
    #[serde(default)]
    suppressed: bool,
    #[serde(flatten)]
    pub(super) operation: Operation,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Profile {
    Rectangle {
        size_mm: [f64; 2],
        #[serde(default)]
        center_mm: [f64; 2],
    },
    Circle {
        radius_mm: f64,
        #[serde(default)]
        center_mm: [f64; 2],
    },
    Polygon {
        points_mm: Vec<[f64; 2]>,
    },
}

#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub(super) enum Plane {
    #[default]
    Xy,
    Xz,
    Yz,
}

#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub(super) enum Axis {
    X,
    Y,
    #[default]
    Z,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum SketchAxis {
    U,
    V,
}

fn full_turn() -> f64 {
    360.0
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Operation {
    Sketch {
        #[serde(default)]
        plane: Plane,
        #[serde(default)]
        origin_mm: [f64; 3],
        profile: Profile,
        #[serde(default)]
        holes: Vec<Profile>,
    },
    Extrude {
        sketch: String,
        distance_mm: f64,
    },
    Revolve {
        sketch: String,
        axis: SketchAxis,
        #[serde(default = "full_turn")]
        angle_deg: f64,
    },
    Sweep {
        sketch: String,
        path_mm: Vec<[f64; 3]>,
        #[serde(default)]
        bend_radius_mm: f64,
    },
    Loft {
        sketches: Vec<String>,
        #[serde(default)]
        ruled: bool,
    },
    Box {
        size_mm: [f64; 3],
        #[serde(default)]
        center_mm: [f64; 3],
    },
    Cylinder {
        #[serde(default)]
        origin_mm: [f64; 3],
        #[serde(default)]
        axis: Axis,
        radius_mm: f64,
        height_mm: f64,
    },
    LinearPattern {
        target: String,
        count: usize,
        step_mm: [f64; 3],
    },
    CircularPattern {
        target: String,
        count: usize,
        #[serde(default)]
        axis: Axis,
        #[serde(default)]
        origin_mm: [f64; 3],
    },
    Union {
        target: String,
        tool: String,
    },
    Subtract {
        target: String,
        tool: String,
    },
    Intersect {
        target: String,
        tool: String,
    },
    Fillet {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        axis: Option<Axis>,
        radius_mm: f64,
    },
    Chamfer {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        axis: Option<Axis>,
        distance_mm: f64,
    },
    Hollow {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        opening: Option<String>,
        thickness_mm: f64,
    },
    Hole {
        target: String,
        center_mm: [f64; 3],
        #[serde(default)]
        axis: Axis,
        diameter_mm: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        depth_mm: Option<f64>,
    },
}

// Coordinates are fixed-length arrays of JSON numbers, which are always finite.
pub(super) fn positive(field: &str, dimensions: &[f64]) -> Result<(), String> {
    if dimensions.iter().all(|n| n.is_finite() && *n > 0.0) {
        Ok(())
    } else {
        Err(format!("{field} must be positive"))
    }
}

impl Profile {
    pub(super) fn validate(&self) -> Result<(), String> {
        match self {
            Self::Rectangle { size_mm, .. } => positive("size_mm", size_mm),
            Self::Circle { radius_mm, .. } => positive("radius_mm", &[*radius_mm]),
            Self::Polygon { points_mm } => {
                if !(3..=1024).contains(&points_mm.len()) {
                    return Err("polygon points_mm needs 3 to 1024 vertices".into());
                }
                Ok(())
            }
        }
    }
}
