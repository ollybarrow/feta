use super::{
    package::{self, Attributes},
    Budget, Instance, Model, Object, Transform, Triangle, MAX_REFERENCES,
};
use crate::model::parse_color;
use std::collections::HashSet;

fn color(value: &str) -> Result<[f32; 4], String> {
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

fn units(a: &Attributes) -> Result<f64, String> {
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

fn id(a: &Attributes, name: &str) -> Result<u32, String> {
    match a.number(name)? {
        0 => Err(format!("{name} must be positive")),
        n => Ok(n),
    }
}

fn instance(a: &Attributes) -> Result<Instance, String> {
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

fn triangle(a: &Attributes, (group, index): (u32, u32)) -> Result<Triangle, String> {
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

pub(super) fn parse(xml: &[u8]) -> Result<Model, String> {
    let mut model = Model::default();
    let mut ids = HashSet::new();
    let mut current = 0;
    let mut budget = Budget::default();
    let mut n_colors = 0;
    package::walk(xml, package::CORE, |path, a| {
        let tag = path.strip_prefix("/model").ok_or("expected 3MF model")?;
        if matches!(
            tag,
            "/resources/object" | "/resources/basematerials" | "/resources/m:colorgroup"
        ) {
            current = id(a, "id")?;
            if !ids.insert(current) {
                return Err(format!("duplicate resource {current}"));
            }
            if ids.len() > MAX_REFERENCES {
                return Err("too many resources".into());
            }
        }
        match tag {
            "" => model.unit = units(a)?,
            "/resources" | "/build" | "/metadata" => {}
            "/resources/basematerials" | "/resources/m:colorgroup" => {
                model.palettes.insert(current, Vec::new());
            }
            "/resources/basematerials/base" | "/resources/m:colorgroup/m:color" => {
                n_colors += 1;
                if n_colors > 1_000_000 {
                    return Err("too many colors".into());
                }
                let key = if tag.ends_with("/base") {
                    "displaycolor"
                } else {
                    "color"
                };
                let palette = model.palettes.get_mut(&current).ok_or("missing palette")?;
                palette.push(color(a.need(key)?)?);
            }
            "/resources/object" => {
                let default = match (a.get("pid"), a.get("pindex")) {
                    (None, None) => (0, 0),
                    (Some(_), Some(_)) => (id(a, "pid")?, a.number("pindex")?),
                    _ => return Err("object color requires pid and pindex".into()),
                };
                let name = a
                    .get("name")
                    .or_else(|| a.get("partnumber"))
                    .map(str::trim)
                    .filter(|name| crate::model::valid_name(name))
                    .unwrap_or_default()
                    .to_owned();
                model.objects.insert(
                    current,
                    Object {
                        name,
                        default,
                        ..Object::default()
                    },
                );
            }
            "/resources/object/mesh" | "/resources/object/components" => {
                let object = model.objects.get_mut(&current).ok_or("missing object")?;
                if std::mem::replace(&mut object.has_body, true) {
                    return Err("multiple mesh or component groups on object".into());
                }
            }
            "/resources/object/mesh/vertices" | "/resources/object/mesh/triangles" => {}
            "/resources/object/mesh/vertices/vertex" => {
                budget.vertices(1)?;
                let point = [a.number::<f64>("x")?, a.number("y")?, a.number("z")?];
                if !point.into_iter().all(f64::is_finite) {
                    return Err("non-finite vertex".into());
                }
                model
                    .objects
                    .get_mut(&current)
                    .ok_or("missing object")?
                    .points
                    .push(point);
            }
            "/resources/object/mesh/triangles/triangle" => {
                budget.triangles(1)?;
                let obj = model.objects.get_mut(&current).ok_or("missing object")?;
                obj.triangles.push(triangle(a, obj.default)?);
            }
            "/resources/object/components/component" => {
                budget.reference()?;
                model
                    .objects
                    .get_mut(&current)
                    .ok_or("missing object")?
                    .components
                    .push(instance(a)?);
            }
            "/build/item" => {
                budget.reference()?;
                match a.get("printable").unwrap_or("true") {
                    "1" | "true" => model.build.push(instance(a)?),
                    "0" | "false" => {}
                    _ => return Err("invalid printable flag".into()),
                }
            }
            _ if tag.ends_with("/metadatagroup") || tag.ends_with("/metadatagroup/metadata") => {}
            _ => return Err(format!("unsupported element {path}")),
        }
        Ok(())
    })?;
    if model.build.is_empty() {
        return Err("build contains no printable items".into());
    }
    for (id, object) in &model.objects {
        if object.components.is_empty() && object.triangles.is_empty() {
            return Err(format!("object {id} has no geometry"));
        }
        for t in &object.triangles {
            if t.vertex.iter().any(|&v| v as usize >= object.points.len()) {
                return Err(format!("vertex index outside object {id}"));
            }
        }
    }
    Ok(model)
}
