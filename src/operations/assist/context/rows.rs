use crate::{
    collision::bvh::Bounds,
    model::{
        math::{add, scale, sub},
        Mesh, Part, Shape, Unit,
    },
    session::Session,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) struct Item<'a> {
    pub position: usize,
    part: &'a Part,
    mesh: &'a Mesh,
}

pub(super) fn index(s: &Session) -> BTreeMap<&str, Item<'_>> {
    s.meshes()
        .into_iter()
        .enumerate()
        .map(|(position, mesh)| {
            let name = mesh.name.as_str();
            let part = s.part(name).expect("session mesh has source");
            (
                name,
                Item {
                    position,
                    part,
                    mesh,
                },
            )
        })
        .collect()
}

pub(in crate::operations::assist) fn kind(shape: &Shape) -> &'static str {
    match shape {
        Shape::Box { .. } => "box",
        Shape::Ellipsoid { .. } => "ellipsoid",
        Shape::Loft { .. } => "loft",
        Shape::Lathe(_) => "lathe",
        Shape::RadialPattern(_) => "radial_pattern",
        Shape::Mesh(_) => "mesh",
        Shape::MeshBuffer(_) => "mesh_buffer",
        Shape::SectionLoft(_) => "section_loft",
        Shape::SplineSurface(_) => "spline_surface",
        Shape::SplinePanel { .. } => "spline_panel",
        Shape::ProfileExtrusion(_) => "profile_extrusion",
    }
}

// Mesh coordinates are floats. Round summaries to six significant figures
// without rounding a small feature to zero when the requested unit is large.
fn concise(x: f64) -> f64 {
    if x == 0. {
        return 0.;
    }
    let factor = 10_f64.powi(5 - x.abs().log10().floor() as i32);
    (x * factor).round() / factor
}

impl Item<'_> {
    fn summary(&self, unit: Unit) -> Value {
        let m = self.mesh;
        let b = Bounds::of(
            m.indices
                .iter()
                .map(|&i| m.positions[i as usize].map(f64::from)),
        );
        let center = scale(add(b.low, b.high), 0.5 / unit.metres()).map(concise);
        let size = scale(sub(b.high, b.low), unit.metres().recip()).map(concise);
        let mut item = json!({"shape":kind(&self.part.shape),"center":center,"size":size});
        if let Some(color) = &self.part.color {
            item["color"] = json!(color);
        }
        item
    }
}

pub(super) struct Row<'a> {
    pub current: Option<&'a Item<'a>>,
    pub previous: Option<&'a Item<'a>>,
}

impl Row<'_> {
    pub fn change(&self) -> &'static str {
        match (self.current, self.previous) {
            (None, _) => "removed",
            (_, None) => "added",
            (Some(now), Some(old)) if now.part == old.part => "unchanged",
            _ => "modified",
        }
    }

    pub fn describe(&self, name: &str, unit: Unit, change: Option<&str>) -> Value {
        let mut item = self
            .current
            .map_or_else(|| json!({}), |now| now.summary(unit));
        item["name"] = json!(name);
        if let Some(change) = change {
            item["change"] = json!(change);
            if let Some(old) = self.previous.filter(|_| change != "unchanged") {
                item["before"] = old.summary(unit);
                if let Some(now) = self.current {
                    let mut fields = Vec::new();
                    if old.part.shape != now.part.shape {
                        fields.push("shape");
                    }
                    if old.part.color != now.part.color {
                        fields.push("color");
                    }
                    if old.part.material != now.part.material {
                        fields.push("material");
                    }
                    item["changedFields"] = json!(fields);
                }
            }
        }
        item
    }
}
