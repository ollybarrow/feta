use super::{wire, Surface};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct Scene {
    #[serde(deserialize_with = "wire::version")]
    pub version: u32,
    #[serde(deserialize_with = "wire::name")]
    pub name: String,
    #[serde(deserialize_with = "wire::parts")]
    pub parts: Vec<Part>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct Part {
    #[serde(deserialize_with = "wire::name")]
    pub name: String,
    #[serde(
        default,
        deserialize_with = "wire::color",
        skip_serializing_if = "Option::is_none"
    )]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Surface>,
    pub shape: Shape,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct Ring {
    #[serde(deserialize_with = "wire::center")]
    pub center: [f64; 3],
    #[serde(deserialize_with = "wire::lengths")]
    pub radius: [f64; 2],
    #[serde(default, skip_serializing_if = "zero")]
    pub twist: f64,
}
fn zero(x: &f64) -> bool {
    *x == 0.0
}

macro_rules! wire_record {
    ($record:ty) => {
        impl wire::Record for $record {
            fn read<'de, M: serde::de::MapAccess<'de>>(map: M) -> Result<Self, M::Error> {
                Self::deserialize(serde::de::value::MapAccessDeserializer::new(map))
            }
        }
        impl<'de> Deserialize<'de> for $record {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                wire::object(d)
            }
        }
        impl Serialize for $record {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                Self::serialize(self, s)
            }
        }
    };
}
wire_record!(Part);
wire_record!(Scene);
wire_record!(Ring);
wire_record!(Surface);
wire_record!(super::Detail);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Shape {
    Mesh(super::shapes::Indexed),
    #[serde(rename = "mesh_buffer")]
    MeshBuffer(super::MeshBuffer),
    #[serde(rename = "section_loft")]
    SectionLoft(super::shapes::Sections),
    Lathe(super::shapes::Lathe),
    #[serde(rename = "radial_pattern")]
    RadialPattern(super::shapes::Pattern),
    Box {
        #[serde(default, deserialize_with = "wire::center")]
        center: [f64; 3],
        #[serde(deserialize_with = "wire::lengths")]
        size: [f64; 3],
    },
    Ellipsoid {
        #[serde(default, deserialize_with = "wire::center")]
        center: [f64; 3],
        #[serde(deserialize_with = "wire::lengths")]
        radii: [f64; 3],
        #[serde(
            default,
            deserialize_with = "wire::segments",
            skip_serializing_if = "Option::is_none"
        )]
        segments: Option<usize>,
    },
    Loft {
        #[serde(deserialize_with = "wire::rings")]
        rings: Vec<Ring>,
        #[serde(
            default,
            deserialize_with = "wire::segments",
            skip_serializing_if = "Option::is_none"
        )]
        segments: Option<usize>,
    },
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.trim() == name
        && !name.chars().any(char::is_control)
}

pub fn parse_color(color: Option<&str>) -> Result<[f32; 4], String> {
    let hex = color.unwrap_or("#cccccc").as_bytes();
    if hex.len() != 7 || hex[0] != b'#' || !hex[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err("color must be #RRGGBB".into());
    }
    let mut result = [1.0; 4];
    for (channel, pair) in result.iter_mut().zip(hex[1..].as_chunks::<2>().0) {
        let v = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap() as f64 / 255.0;
        *channel = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        } as f32;
    }
    Ok(result)
}
