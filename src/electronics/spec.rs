mod footprints;
mod validate;

pub use footprints::catalog;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) type P = [f64; 2];
fn thickness() -> f64 {
    1.6
}
fn clearance() -> f64 {
    0.2
}
fn edge() -> f64 {
    0.25
}
fn color() -> String {
    "#283447".into()
}
fn front() -> String {
    "F.Cu".into()
}
fn rect() -> String {
    "rect".into()
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Board {
    pub version: u32,
    pub name: String,
    pub size_mm: P,
    #[serde(default = "thickness")]
    pub thickness_mm: f64,
    #[serde(default = "clearance")]
    pub clearance_mm: f64,
    #[serde(default = "edge")]
    pub edge_clearance_mm: f64,
    pub components: Vec<Component>,
    #[serde(default)]
    pub traces: Vec<Trace>,
    #[serde(default)]
    pub holes: Vec<Hole>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hole {
    pub at_mm: P,
    pub diameter_mm: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Component {
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub at_mm: P,
    #[serde(default)]
    pub rotation_deg: f64,
    pub body_mm: [f64; 3],
    #[serde(default = "color")]
    pub color: String,
    pub pads: Vec<Pad>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pad {
    pub pin: String,
    pub at_mm: P,
    pub size_mm: P,
    #[serde(default = "rect")]
    pub shape: String,
    #[serde(default)]
    pub drill_mm: f64,
    #[serde(default)]
    pub net: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trace {
    pub net: String,
    #[serde(default = "front")]
    pub layer: String,
    pub width_mm: f64,
    pub points_mm: Vec<P>,
}

impl Component {
    pub fn point(&self, [x, y]: P) -> P {
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        [self.at_mm[0] + x * c + y * s, self.at_mm[1] - x * s + y * c]
    }
}

pub(super) fn parse(mut v: Value) -> Result<Board, String> {
    footprints::expand(&mut v)?;
    let board = serde_json::from_value(v).map_err(|e| format!("board: {e}"))?;
    validate::board(&board)?;
    Ok(board)
}
