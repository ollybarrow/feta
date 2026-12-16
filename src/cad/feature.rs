//! Resolved feature schema. Only normalized, typed inputs cross the CAD bridge.
use crate::model::valid_name;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub(super) enum Kind {
    Sketch,
    Body,
}

#[derive(Debug)]
pub(super) struct Feature {
    pub data: Value,
    pub dependencies: Vec<(String, Kind)>,
    pub kind: Kind,
    pub passthrough: Option<String>,
}

impl Feature {
    // Suppressing a modifier preserves its target, including for booleans.
    fn target(&mut self, id: String) {
        self.dependencies.push((id.clone(), Kind::Body));
        self.passthrough = Some(id);
    }
}

#[derive(Deserialize, Serialize)]
struct Spec {
    id: String,
    #[serde(default)]
    suppressed: bool,
    #[serde(flatten)]
    operation: Operation,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Profile {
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
enum Plane {
    #[default]
    Xy,
    Xz,
    Yz,
}

#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
    #[default]
    Z,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum SketchAxis {
    U,
    V,
}

fn full_turn() -> f64 {
    360.0
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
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
fn positive(field: &str, dimensions: &[f64]) -> Result<(), String> {
    if dimensions.iter().all(|n| n.is_finite() && *n > 0.0) {
        Ok(())
    } else {
        Err(format!("{field} must be positive"))
    }
}

impl Profile {
    fn validate(&self) -> Result<(), String> {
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

pub(super) fn parse(value: Value) -> Result<Feature, String> {
    let spec: Spec = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if !valid_name(&spec.id) {
        return Err(format!("invalid feature id {:?}", spec.id));
    }
    let mut feature = Feature {
        data: serde_json::to_value(&spec).map_err(|e| e.to_string())?,
        dependencies: Vec::new(),
        kind: Kind::Body,
        passthrough: None,
    };
    match spec.operation {
        Operation::Sketch { profile, holes, .. } => {
            profile.validate()?;
            for (i, hole) in holes.iter().enumerate() {
                hole.validate().map_err(|e| format!("holes[{i}]: {e}"))?;
            }
            feature.kind = Kind::Sketch;
        }
        Operation::Extrude {
            sketch,
            distance_mm,
        } => {
            if !distance_mm.is_finite() || distance_mm == 0.0 {
                return Err("extrude distance_mm must be nonzero".into());
            }
            feature.dependencies.push((sketch, Kind::Sketch));
        }
        Operation::Revolve {
            sketch, angle_deg, ..
        } => {
            if !(angle_deg > 0.0 && angle_deg <= 360.0) {
                return Err("revolve angle_deg must be in (0, 360]".into());
            }
            feature.dependencies.push((sketch, Kind::Sketch));
        }
        Operation::Sweep {
            sketch,
            path_mm,
            bend_radius_mm,
        } => {
            if !(2..=128).contains(&path_mm.len())
                || path_mm
                    .iter()
                    .enumerate()
                    .any(|(i, p)| path_mm[..i].contains(p))
            {
                return Err("sweep path_mm needs 2 to 128 distinct 3D points".into());
            }
            if bend_radius_mm < 0.0 {
                return Err("sweep bend_radius_mm must be nonnegative".into());
            }
            feature.dependencies.push((sketch, Kind::Sketch));
        }
        Operation::Loft { sketches, .. } => {
            if !(2..=64).contains(&sketches.len())
                || sketches
                    .iter()
                    .enumerate()
                    .any(|(i, id)| sketches[..i].contains(id))
            {
                return Err("loft needs 2 to 64 distinct sketches".into());
            }
            feature
                .dependencies
                .extend(sketches.into_iter().map(|id| (id, Kind::Sketch)));
        }
        Operation::Box { size_mm, .. } => positive("size_mm", &size_mm)?,
        Operation::Cylinder {
            radius_mm,
            height_mm,
            ..
        } => {
            positive("radius_mm", &[radius_mm])?;
            positive("height_mm", &[height_mm])?;
        }
        Operation::LinearPattern {
            step_mm: [0.0, 0.0, 0.0],
            ..
        } => {
            return Err("linear_pattern step_mm must be a nonzero vector".into());
        }
        Operation::LinearPattern { target, count, .. }
        | Operation::CircularPattern { target, count, .. } => {
            if !(2..=128).contains(&count) {
                return Err("pattern count must be 2 to 128, including the original".into());
            }
            feature.target(target);
        }
        Operation::Union { target, tool }
        | Operation::Subtract { target, tool }
        | Operation::Intersect { target, tool } => {
            if target == tool {
                return Err("target and tool must be distinct".into());
            }
            feature.target(target);
            feature.dependencies.push((tool, Kind::Body));
        }
        Operation::Fillet {
            target, radius_mm, ..
        } => {
            positive("radius_mm", &[radius_mm])?;
            feature.target(target);
        }
        Operation::Chamfer {
            target,
            distance_mm,
            ..
        } => {
            positive("distance_mm", &[distance_mm])?;
            feature.target(target);
        }
        Operation::Hollow {
            target,
            opening,
            thickness_mm,
        } => {
            positive("thickness_mm", &[thickness_mm])?;
            if opening
                .as_deref()
                .is_some_and(|s| !matches!(s, "+x" | "-x" | "+y" | "-y" | "+z" | "-z"))
            {
                return Err("opening must be +x, -x, +y, -y, +z or -z".into());
            }
            feature.target(target);
        }
        Operation::Hole {
            target,
            diameter_mm,
            depth_mm,
            ..
        } => {
            positive("diameter_mm", &[diameter_mm])?;
            if let Some(depth) = depth_mm {
                positive("depth_mm", &[depth])?;
            }
            feature.target(target);
        }
    }
    for (id, _) in &feature.dependencies {
        if !valid_name(id) {
            return Err(format!("invalid feature reference {id:?}"));
        }
    }
    Ok(feature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn profile_defaults_and_sketch_dependencies() {
        let sketch = parse(json!({
            "id": "s", "op": "sketch",
            "profile": {"type": "rectangle", "size_mm": [20, 10]},
            "holes": [{"type": "circle", "radius_mm": 2}]
        }))
        .unwrap();
        assert_eq!(sketch.kind, Kind::Sketch);
        assert_eq!(sketch.data["plane"], "xy");
        assert_eq!(sketch.data["origin_mm"], json!([0.0, 0.0, 0.0]));
        assert_eq!(sketch.data["holes"][0]["center_mm"], json!([0.0, 0.0]));
        assert_eq!(sketch.data["suppressed"], false);
        let body = parse(json!({"op":"extrude","id":"b","sketch":"s","distance_mm":-3})).unwrap();
        assert_eq!(body.dependencies, [("s".into(), Kind::Sketch)]);
        assert_eq!(body.data["distance_mm"], -3.0);
        let rev = parse(json!({"op":"revolve","id":"r","sketch":"s","axis":"v"})).unwrap();
        assert_eq!(rev.data["angle_deg"], 360.0);
    }

    #[test]
    fn sweep_and_loft_keep_section_order_and_defaults() {
        let sweep = parse(json!({"id":"bar","op":"sweep","sketch":"s",
            "path_mm":[[0,0,0],[0,0,40],[10,0,40]]}))
        .unwrap();
        assert_eq!(sweep.dependencies, [("s".into(), Kind::Sketch)]);
        assert_eq!(sweep.data["bend_radius_mm"], 0.0);
        let loft = parse(json!({"id":"body","op":"loft","sketches":["s","m","e"]})).unwrap();
        assert_eq!(
            loft.dependencies,
            ["s", "m", "e"].map(|id| (id.into(), Kind::Sketch))
        );
        assert_eq!(loft.data["ruled"], false);
    }

    #[test]
    fn modifiers_preserve_target() {
        let cut =
            parse(json!({"op":"subtract","id":"cut","target":"a","tool":"b","suppressed":true}))
                .unwrap();
        assert_eq!(
            cut.dependencies,
            [("a".into(), Kind::Body), ("b".into(), Kind::Body)]
        );
        assert_eq!(cut.passthrough.as_deref(), Some("a"));
        let hole =
            parse(json!({"op":"hole","id":"h","target":"a","center_mm":[0,0,0],"diameter_mm":2}))
                .unwrap();
        assert_eq!(hole.passthrough.as_deref(), Some("a"));
        assert_eq!(hole.data["axis"], "z");
        assert!(hole.data.get("depth_mm").is_none());
    }

    #[test]
    fn rejects_invalid_features_before_geometry() {
        for value in [
            json!({"id":"","op":"box","size_mm":[1,1,1]}),
            json!({"id":"b","op":"box","size_mm":[1,0,1]}),
            json!({"id":"b","op":"box","size_mm":[1,1,1],"extra":true}),
            json!({"id":"s","op":"sketch","profile":{"type":"circle","radius_mm":1,"extra":true}}),
            json!({"id":"s","op":"sketch","profile":{"type":"polygon","points_mm":[[0,0],[1,1]]}}),
            json!({"id":"b","op":"extrude","sketch":"s","distance_mm":0}),
            json!({"id":"b","op":"revolve","sketch":"s","axis":"u","angle_deg":361}),
            json!({"id":"b","op":"sweep","sketch":"s","path_mm":[[0,0,0]]}),
            json!({"id":"b","op":"sweep","sketch":"s","path_mm":[[0,0,0],[0,0,0]]}),
            json!({"id":"b","op":"sweep","sketch":"s","path_mm":[[0,0,0],[0,0,1]],"bend_radius_mm":-2}),
            json!({"id":"b","op":"loft","sketches":["s"]}),
            json!({"id":"b","op":"loft","sketches":["s","s"]}),
            json!({"id":"b","op":"cylinder","radius_mm":1,"height_mm":3,"axis":"u"}),
            json!({"id":"b","op":"linear_pattern","target":"a","count":3,"step_mm":[0,0,0]}),
            json!({"id":"b","op":"circular_pattern","target":"a","count":129}),
            json!({"id":"b","op":"union","target":"a","tool":"a"}),
            json!({"id":"b","op":"fillet","target":" a","radius_mm":2}),
            json!({"id":"b","op":"chamfer","target":"a","distance_mm":-1}),
            json!({"id":"b","op":"hollow","target":"a","thickness_mm":1,"opening":"x"}),
            json!({"id":"b","op":"hole","target":"a","center_mm":[0,0,0],"diameter_mm":2,"depth_mm":0}),
        ] {
            assert!(parse(value.clone()).is_err(), "accepted {value}");
        }
    }
}
