use super::{valid_name, Result, Scene, Session, Value};
use serde::Deserialize;

pub(super) fn arg<'a, T: Deserialize<'a>>(a: &'a Value, key: &str) -> Result<T> {
    let value = a.get(key).ok_or_else(|| format!("missing {key}"))?;
    T::deserialize(value).map_err(|e| format!("invalid {key}: {e}").into())
}

pub(super) fn optional<'a, T: Deserialize<'a>>(a: &'a Value, key: &str, default: T) -> Result<T> {
    if a.get(key).is_some() {
        arg(a, key)
    } else {
        Ok(default)
    }
}

pub(super) fn name<'a>(a: &'a Value, key: &str) -> Result<&'a str> {
    let text: &str = arg(a, key)?;
    if !valid_name(text) {
        return Err(format!("invalid {key}").into());
    }
    Ok(text)
}

pub(super) fn axis(a: &Value) -> Result<usize> {
    match arg(a, "axis")? {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("axis must be x, y or z".into()),
    }
}

pub(super) fn positive(x: f64) -> Result<f64> {
    if x > 0. {
        Ok(x)
    } else {
        Err("expected a positive length or factor".into())
    }
}

pub(super) fn lengths<const N: usize>(values: [f64; N]) -> Result<[f64; N]> {
    for v in values {
        positive(v)?;
    }
    Ok(values)
}

pub(super) fn gap(a: &Value, key: &str) -> Result<f64> {
    let v = optional(a, key, 0.)?;
    if v < 0. {
        return Err(format!("{key} cannot be negative").into());
    }
    Ok(v)
}

pub(super) fn index(scene: &Scene, n: &str) -> Result<usize> {
    scene
        .parts
        .iter()
        .position(|p| p.name == n)
        .ok_or_else(|| format!("unknown part {n:?}").into())
}

pub(super) fn input_scene(args: &mut Value) -> Result<Option<Session>> {
    let Some(scene) = args.get_mut("scene") else {
        return Ok(None);
    };
    let mut supplied = Session::default();
    supplied.load(serde_json::from_value(scene.take())?)?;
    Ok(Some(supplied))
}
