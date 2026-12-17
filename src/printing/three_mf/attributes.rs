//! Decode 3MF attributes into validated model values.
use super::{
    package::{self, Attributes},
    Instance, Transform, Triangle,
};
use crate::model::parse_color;

pub(super) fn color(value: &str) -> Result<[f32; 4], String> {
    if value.len() != 9 {
        return parse_color(Some(value));
    }
    if !value.is_ascii() || !value.as_bytes()[7..].iter().all(u8::is_ascii_hexdigit) {
        return Err("expected #RRGGBB or #RRGGBBAA".into());
    }
    let mut rgba = parse_color(Some(&value[..7]))?;
    rgba[3] = u8::from_str_radix(&value[7..], 16).map_err(|_| "invalid alpha")? as f32 / 255.;
    Ok(rgba)
}

pub(super) fn units(a: &Attributes) -> Result<f64, String> {
    for prefix in a.get("requiredextensions").unwrap_or("").split_whitespace() {
        if a.get(&format!("xmlns:{prefix}")) != Some(package::MATERIAL) {
            return Err(format!("unsupported required extension {prefix}"));
        }
    }
    match a.get("unit").unwrap_or("millimeter") {
        "micron" => Ok(1e-6),
        "millimeter" => Ok(1e-3),
        "centimeter" => Ok(1e-2),
        "inch" => Ok(0.0254),
        "foot" => Ok(0.3048),
        "meter" => Ok(1.),
        unit => Err(format!("unsupported unit {unit}")),
    }
}

pub(super) fn id(a: &Attributes, name: &str) -> Result<u32, String> {
    match a.number(name)? {
        0 => Err(format!("{name} must be positive")),
        n => Ok(n),
    }
}

pub(super) fn instance(a: &Attributes) -> Result<Instance, String> {
    let mut transform = Transform::IDENTITY;
    if let Some(value) = a.get("transform") {
        let mut numbers = value.split_whitespace();
        for n in transform.0.iter_mut().flatten() {
            *n = numbers
                .next()
                .and_then(|n| n.parse().ok())
                .ok_or("expected 12 transform values")?;
        }
        if numbers.next().is_some() {
            return Err("expected 12 transform values".into());
        }
        transform.check()?;
    }
    Ok(Instance {
        object: id(a, "objectid")?,
        transform,
    })
}

pub(super) fn triangle(a: &Attributes, (group, index): (u32, u32)) -> Result<Triangle, String> {
    let vertex = [a.number("v1")?, a.number("v2")?, a.number("v3")?];
    let palette = if a.get("pid").is_some() {
        id(a, "pid")?
    } else {
        group
    };
    let mut colors = [index; 3];
    if a.get("p1").is_some() {
        if palette == 0 {
            return Err("triangle color requires a property group".into());
        }
        colors.fill(a.number("p1")?);
    } else if palette != group || a.get("p2").is_some() || a.get("p3").is_some() {
        return Err("triangle color requires p1".into());
    }
    for (i, key) in [(1, "p2"), (2, "p3")] {
        if a.get(key).is_some() {
            colors[i] = a.number(key)?;
        }
    }
    Ok(Triangle {
        vertex,
        palette,
        colors,
    })
}
