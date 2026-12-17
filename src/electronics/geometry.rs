//! Model the finished laminate and the copper artwork in board coordinates.
//! A PCB point (x, y) is (x, height, y) in the Y-up Feta scene.
mod solid;

use super::spec::{Board, Component, P};
use crate::model::Part;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
pub(crate) use solid::drilled_panel;
use solid::{board, outline, Solid};

fn transform(c: &Component, shape: Vec<P>) -> Vec<P> {
    shape.into_iter().map(|p| c.point(p)).collect()
}

fn components(c: &Component, b: &Board, parts: &mut Vec<Part>) -> Result<(), String> {
    let [w, h, height] = c.body_mm;
    let header = c.footprint.starts_with("Header_1x");
    let mut contacts = Solid::default();
    let mut metal = Solid::default();
    for p in &c.pads {
        let edge = transform(c, outline(p.at_mm, p.size_mm, &p.shape));
        let holes = if p.drill_mm > 0. {
            vec![outline(c.point(p.at_mm), [p.drill_mm; 2], "circle")]
        } else {
            vec![]
        };
        contacts.extrude(edge.clone(), holes.clone(), 0., 0.05)?;
        if p.drill_mm > 0. {
            contacts.extrude(edge, holes, -b.thickness_mm - 0.05, -b.thickness_mm)?;
        }
        if header {
            let side = (p.drill_mm * 0.62).clamp(0.15, 0.65);
            metal.extrude(
                transform(c, outline(p.at_mm, [side; 2], "rect")),
                vec![],
                -b.thickness_mm - 1.,
                height + 6.05,
            )?;
        }
    }
    if !contacts.is_empty() {
        parts.push(contacts.part(format!("{} pads", c.reference), "#E2AB52", true));
    }
    if c.footprint != "TestPoint" {
        let mut body = Solid::default();
        body.extrude(
            transform(c, outline([0.; 2], [w, h], "rect")),
            vec![],
            0.05,
            height + 0.05,
        )?;
        parts.push(body.part(c.reference.clone(), &c.color, false));
    }
    if matches!(c.footprint.as_str(), "R_0805" | "C_0805" | "LED_0805") {
        for side in [-1., 1.] {
            metal.extrude(
                transform(
                    c,
                    outline([side * w * 0.415, 0.], [0.2 * w, h + 0.03], "rect"),
                ),
                vec![],
                0.05,
                height + 0.08,
            )?;
        }
    } else if matches!(c.footprint.as_str(), "SOIC_8" | "DIP_8") {
        for p in &c.pads {
            let x = p.at_mm[0];
            let len = (x.abs() - w / 2.).max(0.1);
            metal.extrude(
                transform(
                    c,
                    outline(
                        [x - x.signum() * len / 2., p.at_mm[1]],
                        [len + 0.22, 0.38],
                        "rect",
                    ),
                ),
                vec![],
                0.05,
                0.4,
            )?;
        }
    } else if c.footprint == "Terminal_2" {
        for p in &c.pads {
            metal.extrude(
                outline(c.point(p.at_mm), [3.; 2], "circle"),
                vec![],
                height + 0.05,
                height + 0.38,
            )?;
        }
    }
    if !metal.is_empty() {
        parts.push(metal.part(
            format!("{} contacts", c.reference),
            if header { "#F5C453" } else { "#C2CBD2" },
            true,
        ));
    }
    Ok(())
}

pub(super) fn geometry(b: &Board) -> Result<Vec<Part>, String> {
    let mut parts = vec![board(b)?];
    let mut copper: [Vec<Vec<P>>; 2] = [vec![], vec![]];
    for trace in &b.traces {
        let bottom = trace.layer == "B.Cu";

        for pair in trace.points_mm.windows(2) {
            let [x, z] = pair[0];
            let dx = pair[1][0] - x;
            let dz = pair[1][1] - z;
            let len = dx.hypot(dz);
            let [c, s] = [dx / len, dz / len];
            let ring = outline(
                [len / 2., 0.],
                [len + trace.width_mm, trace.width_mm],
                "oval",
            )
            .into_iter()
            .map(|[a, b]| [x + c * a - s * b, z + s * a + c * b])
            .collect();
            copper[usize::from(bottom)].push(ring);
        }
    }
    // Fuse track ends and branches on each side, then trim the artwork
    // to the pad outlines. Leave the plated bores open through both layers.
    for (side, tracks) in ["F.Cu", "B.Cu"].into_iter().zip(copper) {
        if tracks.is_empty() {
            continue;
        }
        let y = if side == "B.Cu" {
            -b.thickness_mm - 0.035
        } else {
            0.
        };
        let mut masks = vec![];
        for c in &b.components {
            for pad in &c.pads {
                if side == "F.Cu" || pad.drill_mm > 0. {
                    masks.push(transform(c, outline(pad.at_mm, pad.size_mm, &pad.shape)));
                }
            }
        }
        for hole in &b.holes {
            masks.push(outline(hole.at_mm, [hole.diameter_mm; 2], "circle"));
        }
        let mut solid = Solid::default();
        for shape in tracks.overlay(&masks, OverlayRule::Difference, FillRule::NonZero) {
            let mut rings = shape.into_iter();
            if let Some(outer) = rings.next() {
                let holes = rings
                    .map(|mut h| {
                        h.reverse();
                        h
                    })
                    .collect();
                solid.extrude(outer, holes, y, y + 0.035)?;
            }
        }
        if !solid.is_empty() {
            parts.push(solid.part(format!("PCB {side}"), "#62C39B", true));
        }
    }
    for c in &b.components {
        components(c, b, &mut parts)?;
    }
    Ok(parts)
}
