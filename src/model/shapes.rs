use super::{wire, Shape};
use serde::{Deserialize, Deserializer, Serialize};

fn attribute<'de, D, T>(input: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Vec::deserialize(input).map(Some)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Indexed {
    pub positions: Vec<[f64; 3]>,
    pub indices: Vec<u32>,
    #[serde(
        default,
        deserialize_with = "attribute",
        skip_serializing_if = "Option::is_none"
    )]
    pub normals: Option<Vec<[f64; 3]>>,
    #[serde(
        default,
        deserialize_with = "attribute",
        skip_serializing_if = "Option::is_none"
    )]
    pub texcoords: Option<Vec<[f32; 2]>>,
    #[serde(
        default,
        deserialize_with = "attribute",
        skip_serializing_if = "Option::is_none"
    )]
    pub colors: Option<Vec<[f32; 4]>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sections {
    pub sections: Vec<Vec<[f64; 3]>>,
    #[serde(default = "cap")]
    pub cap_start: bool,
    #[serde(default = "cap")]
    pub cap_end: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flat_sides: bool,
}
fn cap() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lathe {
    #[serde(default, deserialize_with = "wire::center")]
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    pub profile: Vec<[f64; 2]>,
    #[serde(default = "resolution")]
    pub segments: usize,
    #[serde(default)]
    pub closed: bool,
}
fn resolution() -> usize {
    32
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    #[serde(default, deserialize_with = "wire::center")]
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    pub count: usize,
    pub shape: Box<Shape>,
}
