use super::{json, Fault, Part, Value, KINDS};
use std::collections::BTreeSet;

const BEARING: &[&str] = &["bore", "outside", "width"];
const MOTOR: &[&str] = &["side", "length", "shaft", "projection", "mountPitch"];
const BODY: &[&str] = &["width", "depth", "height"];

fn fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "bearing" => BEARING,
        "motor" => MOTOR,
        _ => BODY,
    }
}

pub(super) fn schema() -> Value {
    let mut choices = Vec::new();
    for &kind in KINDS {
        let mut dimensions = json!({});
        for &key in fields(kind) {
            dimensions[key] = json!({"type":"number","minimum":0.001,"maximum":10000});
        }
        choices.push(json!({"type":"object","additionalProperties":false,
            "required":["kind","brand","partNumber","sourceUrl","dimensionsMm"],
            "properties":{
                "kind":{"const":kind,"type":"string"},
                "brand":{"type":"string","minLength":1,"maxLength":60},
                "partNumber":{"type":"string","minLength":1,"maxLength":60},
                "sourceUrl":{"type":"string","minLength":1,"maxLength":512,"pattern":"^https?://"},
                "dimensionsMm":{"type":"object","additionalProperties":false,"required":fields(kind),"properties":dimensions}
            }}));
    }
    json!({"type":"array","minItems":1,"maxItems":512,"items":{"oneOf":choices},
        "description":"User datasheet rows in mm. Bearing bore, outside diameter and axial width. Square motor side, body length, shaft diameter, shaft projection from face and square mounting pitch. Electronic and connector body width, depth and height."})
}

pub(super) fn mm(key: &str, v: &Value) -> Result<f64, Fault> {
    v.as_f64()
        .filter(|n| (0.001..=10000.).contains(n))
        .ok_or_else(|| format!("{key} must be 0.001 to 10000 mm").into())
}

fn source_link(s: &str) -> bool {
    let host = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .and_then(|v| v.split(['/', '?', '#']).next())
        .unwrap_or_default();
    s.len() <= 512
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '<' | '>'))
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

fn parse_one(row: &Value) -> Result<Part, Fault> {
    if row.as_object().is_none_or(|m| m.len() != 5) {
        return Err("expected kind, brand, partNumber, sourceUrl and dimensionsMm only".into());
    }
    let kind = KINDS
        .iter()
        .copied()
        .find(|k| row["kind"] == *k)
        .ok_or("unknown kind")?;
    let label = |key: &str| {
        row[key]
            .as_str()
            .filter(|s| crate::model::valid_name(s) && s.len() <= 60 && !s.contains(':'))
            .ok_or_else(|| {
                format!("invalid {key}. Use 1..60 bytes without colons or leading/trailing spaces")
            })
    };
    let (brand, pn) = (label("brand")?, label("partNumber")?);
    let link = row["sourceUrl"]
        .as_str()
        .filter(|s| source_link(s))
        .ok_or("expected a public HTTP(S) sourceUrl without credentials")?;
    let d = &row["dimensionsMm"];
    if d.as_object().is_none_or(|m| m.len() != fields(kind).len()) {
        return Err(format!("expected dimensionsMm with {:?} only", fields(kind)).into());
    }
    for &key in fields(kind) {
        mm(key, &d[key])?;
    }
    let number = |key: &str| d[key].as_f64().unwrap();
    if kind == "bearing" && number("bore") >= number("outside") {
        return Err("bearing bore must be below outside diameter".into());
    }
    if kind == "motor"
        && (number("shaft") >= number("side")
            || number("mountPitch") >= number("side")
            || number("shaft") >= std::f64::consts::SQRT_2 * number("mountPitch"))
    {
        return Err("motor shaft and mounting pattern must fit the frame without overlap".into());
    }
    Ok(Part::new(
        format!("user:{brand}:{pn}"),
        kind,
        brand,
        pn,
        link,
        d.clone(),
    ))
}

pub(super) fn parse(a: &Value) -> Result<Vec<Part>, Fault> {
    let Some(raw) = a.get("specs") else {
        return Ok(Vec::new());
    };
    let rows = raw
        .as_array()
        .filter(|v| (1..=512).contains(&v.len()))
        .ok_or("expected 1 to 512 specs")?;
    let mut seen = BTreeSet::new();
    let mut parts = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let part = parse_one(row).map_err(|e| format!("specs[{i}]: {}", e.message))?;
        if !seen.insert(part.id.to_lowercase()) {
            return Err(format!("specs[{i}]: duplicate brand and partNumber").into());
        }
        parts.push(part);
    }
    Ok(parts)
}
