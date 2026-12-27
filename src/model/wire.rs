use super::math::{check_segments, valid_coord, valid_length};
use super::types::{parse_color, valid_name, Ring};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::{fmt, marker::PhantomData};

// The default serde struct visitor also accepts positional arrays. The scene
// format requires objects and reports duplicate keys as well as unknown keys.
pub(super) trait Record: Sized {
    fn read<'de, M: MapAccess<'de>>(map: M) -> Result<Self, M::Error>;
}
impl Record for super::SplineSurface {
    fn read<'de, M: MapAccess<'de>>(map: M) -> Result<Self, M::Error> {
        Self::deserialize(de::value::MapAccessDeserializer::new(map))
    }
}
pub(super) fn object<'de, D: Deserializer<'de>, T: Record>(d: D) -> Result<T, D::Error> {
    struct Object<T>(PhantomData<T>);
    impl<'de, T: Record> Visitor<'de> for Object<T> {
        type Value = T;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an object")
        }
        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::read(map)
        }
    }
    d.deserialize_map(Object(PhantomData))
}

// Missing overrides inherit preset values. Explicit nulls are not numbers.
pub(super) fn supplied<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

pub(super) fn version<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = u32::deserialize(d)?;
    if v != 1 {
        return Err(de::Error::custom("expected scene version 1"));
    }
    Ok(v)
}
pub(super) fn name<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let name = String::deserialize(d)?;
    if !valid_name(&name) {
        return Err(de::Error::custom("invalid name"));
    }
    Ok(name)
}
pub(super) fn color<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let color = String::deserialize(d)?;
    parse_color(Some(&color)).map_err(de::Error::custom)?;
    Ok(Some(color))
}
pub(super) fn center<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 3], D::Error> {
    let v = <[f64; 3]>::deserialize(d)?;
    if !v.into_iter().all(valid_coord) {
        return Err(de::Error::custom("invalid center"));
    }
    Ok(v)
}
pub(super) fn lengths<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<[f64; N], D::Error>
where
    [f64; N]: Deserialize<'de>,
{
    let lengths = <[f64; N]>::deserialize(d)?;
    if !lengths.into_iter().all(valid_length) {
        return Err(de::Error::custom(
            "dimensions must be positive and at most 1e9",
        ));
    }
    Ok(lengths)
}
pub(super) fn segments<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    let n = usize::deserialize(d)?;
    check_segments(n).map_err(de::Error::custom)?;
    Ok(Some(n))
}
fn list<'de, T: Deserialize<'de>, D: Deserializer<'de>, const MIN: usize, const MAX: usize>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct List<T, const MIN: usize, const MAX: usize>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MIN: usize, const MAX: usize> Visitor<'de>
        for List<T, MIN, MAX>
    {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            write!(f, "{MIN}..={MAX} items")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Vec<T>, A::Error> {
            let mut items = Vec::with_capacity(s.size_hint().unwrap_or(0).min(MAX));
            while let Some(item) = s.next_element()? {
                if items.len() == MAX {
                    return Err(de::Error::custom(format!("maximum {MAX} items")));
                }
                items.push(item);
            }
            if items.len() < MIN {
                return Err(de::Error::custom(format!("expected at least {MIN} items")));
            }
            Ok(items)
        }
    }
    d.deserialize_seq(List::<T, MIN, MAX>(PhantomData))
}
pub(super) fn parts<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    list::<_, _, 0, 512>(d)
}
pub(super) fn rings<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Ring>, D::Error> {
    list::<_, _, 2, 1024>(d)
}
