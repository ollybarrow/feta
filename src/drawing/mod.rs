//! Orthographic engineering drawings from the authored triangle meshes.
//! All coordinates here are millimetres, with positive Y up on the page.
mod document;
pub(crate) mod drill;
mod geometry;
mod output;
pub(crate) use output::dxf_start;
mod page;
mod visibility;

use crate::model::{math::V, Mesh};

type Point = [f64; 2];
type Segment = [Point; 2];

#[derive(Clone, Copy)]
enum View {
    Front,
    Side,
    Top,
}

impl View {
    // Match the orthographic cameras in preview. The third axis increases
    // towards the viewer and also selects the section plane coordinate.
    fn project(self, [x, y, z]: [f32; 3]) -> V {
        match self {
            Self::Front => [x, y, z],
            Self::Side => [-z, y, x],
            Self::Top => [x, -z, y],
        }
        .map(|x| f64::from(x) * 1000.)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Front => "FRONT",
            Self::Side => "SIDE",
            Self::Top => "TOP",
        }
    }

    fn axis(self) -> char {
        match self {
            Self::Front => 'Z',
            Self::Side => 'X',
            Self::Top => 'Y',
        }
    }
}

/// Draw a dimensioned A3 sheet or individual front, side or top view.
/// Single-view DXF contains geometry only, at 1:1 in world millimetres.
/// For a section, supply the signed Z, X or Y coordinate respectively.
pub fn encode(
    meshes: &[&Mesh],
    extension: &str,
    view: &str,
    section_mm: Option<f64>,
) -> Result<Vec<u8>, String> {
    let format = extension.to_ascii_lowercase();
    if !matches!(format.as_str(), "svg" | "pdf" | "dxf") {
        return Err("drawing output must be .svg, .pdf or .dxf".into());
    }
    let views: &[View] = match view {
        "sheet" if section_mm.is_some() => return Err("choose a single view for a section".into()),
        "sheet" => &[View::Front, View::Side, View::Top],
        "front" => &[View::Front],
        "side" => &[View::Side],
        "top" => &[View::Top],
        _ => return Err("choose sheet, front, side or top".into()),
    };
    if section_mm.is_some_and(|v| !v.is_finite()) {
        return Err("section coordinate must be finite".into());
    }
    if meshes.is_empty() {
        return Err("no meshes to draw".into());
    }
    let mut total = 0;
    for mesh in meshes {
        total += mesh.indices.len() / 3;
        if total > 2_000_000 {
            return Err("drawing exceeds 2000000 triangles".into());
        }
        if mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.positions.len())
            || !mesh.positions.iter().flatten().all(|n| n.is_finite())
        {
            return Err(format!("invalid triangles in part {:?}", mesh.name));
        }
    }

    let mut drawings = Vec::new();
    for &view in views {
        let lines = geometry::draw(meshes, view, section_mm)?;
        if lines.is_empty() {
            return Err(if section_mm.is_some() {
                "section plane misses the model or has no line intersections"
            } else {
                "no drawable edges in this view"
            }
            .into());
        }
        if format == "dxf" && views.len() == 1 {
            return Ok(output::dxf(&page::Page::geometry(lines)));
        }
        drawings.push((view, lines));
    }
    let page = page::sheet(drawings, meshes, section_mm);
    Ok(match format.as_str() {
        "svg" => output::svg(&page),
        "pdf" => output::pdf(&page),
        _ => output::dxf(&page),
    })
}
