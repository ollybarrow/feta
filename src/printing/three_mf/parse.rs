use super::{
    attributes::{color, id, instance, triangle, units},
    package, Budget, Model, Object, MAX_REFERENCES,
};
use std::collections::HashSet;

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
