//! Closed loops only. No construction lines, part labels or sheet border
//! can inadvertently become extra cuts in a CAM import.
use super::{layout::Placement, Panel, Point};
use crate::drawing;
use std::fmt::Write;

fn map([u, v]: Point, panel: &Panel, slot: Placement) -> Point {
    let x = (u - panel.min[0]) * 1000.;
    let y = (v - panel.min[1]) * 1000.;
    let [dx, dy] = if slot.rotated {
        [panel.size[1] - y, x]
    } else {
        [x, y]
    };
    [slot.origin[0] + dx, slot.origin[1] + dy]
}

pub(super) fn write(panels: &[Panel], slots: &[Placement]) -> Result<(Vec<u8>, usize), String> {
    let mut text = drawing::dxf_start(&[("0", 7), ("CUT_INNER", 4), ("CUT_OUTER", 1)]);
    let mut count = 0;
    for (inside, layer) in [(true, "CUT_INNER"), (false, "CUT_OUTER")] {
        for (panel, &slot) in panels.iter().zip(slots) {
            let rings = if inside {
                &panel.rings[1..]
            } else {
                &panel.rings[..1]
            };
            for ring in rings {
                let id = 0x100 + count;
                writeln!(text,"0\nLWPOLYLINE\n5\n{id:X}\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbPolyline\n90\n{}\n70\n1",ring.len()).unwrap();
                let mut prev = map(ring[ring.len() - 1], panel, slot);
                for &point in ring {
                    let [x, y] = map(point, panel, slot);
                    if (x - prev[0]).hypot(y - prev[1]) < 1e-8 {
                        return Err("cut edge too small for DXF precision".into());
                    }
                    writeln!(text, "10\n{x:.9}\n20\n{y:.9}").unwrap();
                    prev = [x, y];
                }
                count += 1;
            }
        }
    }
    text.push_str("0\nENDSEC\n0\nEOF\n");
    Ok((text.into_bytes(), count))
}
