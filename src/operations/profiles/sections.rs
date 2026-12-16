use super::*;

pub(super) const TOOLS: &[Spec] = &[
    profile!(
        i_beam(width_mm = 40, height_mm = 80, web_mm = 4, flange_mm = 6),
        "I section with equal upper and lower flanges and a centered web.",
        {
            let (x, y, w) = (width_mm / 2., height_mm / 2., web_mm / 2.);
            let f = y - flange_mm;
            check(w < x && f > 0., "web must be narrower than width and both flanges must fit")?;
            polygon([[-x, -y], [x, -y], [x, -f], [w, -f], [w, f], [x, f], [x, y], [-x, y], [-x, f], [-w, f], [-w, -f], [-x, -f]])
        }
    ),
    profile!(
        tee(width_mm = 30, height_mm = 24, web_mm = 4, flange_mm = 5),
        "T section with flange across the top of a centered stem.",
        {
            let (x, y, w) = (width_mm / 2., height_mm / 2., web_mm / 2.);
            let f = y - flange_mm;
            check(w < x && f > -y, "web and flange must fit inside the section")?;
            polygon([[-w, -y], [w, -y], [w, f], [x, f], [x, y], [-x, y], [-x, f], [-w, f]])
        }
    ),
    profile!(
        channel(width_mm = 25, height_mm = 40, web_mm = 3, flange_mm = 4),
        "C channel opening toward positive U with equal returns.",
        {
            let (x, y) = (width_mm / 2., height_mm / 2.);
            let (w, f) = (web_mm - x, y - flange_mm);
            check(w < x && f > 0., "web and flanges must leave an open channel")?;
            polygon([[-x, -y], [x, -y], [x, -f], [w, -f], [w, f], [x, f], [x, y], [-x, y]])
        }
    ),
    profile!(angle(width_mm = 30, height_mm = 40, wall_mm = 3), "L angle with equal wall thickness on both legs.", {
        let (x, y, t) = (width_mm / 2., height_mm / 2., wall_mm);
        check(t < width_mm.min(height_mm), "wall must fit inside both legs")?;
        polygon([[-x, -y], [x, -y], [x, t - y], [t - x, t - y], [t - x, y], [-x, y]])
    }),
    profile!(
        z_section(top_mm = 18, bottom_mm = 24, height_mm = 32, wall_mm = 2),
        "Z section with centered web and unequal flange widths including the web.",
        {
            let (t, y) = (wall_mm / 2., height_mm / 2.);
            let (a, b) = (t - bottom_mm, top_mm - t);
            check(a < -t && b > t && wall_mm < y, "both flanges must project and leave room for the web")?;
            polygon([[a, -y], [t, -y], [t, y - wall_mm], [b, y - wall_mm], [b, y], [-t, y], [-t, wall_mm - y], [a, wall_mm - y]])
        }
    ),
    profile!(
        hat_channel(crown_mm = 28, height_mm = 15, foot_mm = 8, wall_mm = 2),
        "Top hat rail with outward feet. Crown is outside width and each foot projects beyond a leg.",
        {
            let (x, y, t) = (crown_mm / 2., height_mm / 2., wall_mm);
            let f = x + foot_mm;
            check(t < x.min(y), "wall must leave clearance under the crown")?;
            polygon([
                [-f, -y],
                [t - x, -y],
                [t - x, y - t],
                [x - t, y - t],
                [x - t, -y],
                [f, -y],
                [f, t - y],
                [x, t - y],
                [x, y],
                [-x, y],
                [-x, t - y],
                [-f, t - y],
            ])
        }
    ),
    profile!(
        box_tube(width_mm = 50, height_mm = 30, wall_mm = 2),
        "Hollow rectangular section with a uniform wall and sharp corners.",
        {
            let (w, h) = (width_mm - 2. * wall_mm, height_mm - 2. * wall_mm);
            check(w > 1e-7 && h > 1e-7, "wall must leave an internal cavity")?;
            Ok(Sketch {
                outline: Rectangle(width_mm, height_mm),
                holes: vec![Rectangle(w, h)],
            })
        }
    ),
    profile!(
        dovetail_rail(base_width_mm = 36, base_height_mm = 5, neck_mm = 12, head_mm = 20, rise_mm = 8),
        "Male dovetail rising from a flat rail with independently sized neck and head.",
        {
            let (b, n, h) = (base_width_mm / 2., neck_mm / 2., head_mm / 2.);
            let y = (base_height_mm + rise_mm) / 2.;
            let shoulder = y - rise_mm;
            check(n < h && h <= b, "head must exceed neck width and fit the base")?;
            polygon([[-b, -y], [b, -y], [b, shoulder], [n, shoulder], [h, y], [-h, y], [-n, shoulder], [-b, shoulder]])
        }
    ),
    profile!(
        t_slot(width_mm = 40, height_mm = 25, mouth_mm = 8, lip_mm = 5, pocket_mm = 18, pocket_height_mm = 9),
        "Block section with a centered undercut T slot opening through its top.",
        {
            let (x, y, m, p) = (width_mm / 2., height_mm / 2., mouth_mm / 2., pocket_mm / 2.);
            let lip = y - lip_mm;
            let floor = lip - pocket_height_mm;
            check(m < p && p < x && floor > -y, "pocket must exceed mouth width and leave side and bottom walls")?;
            polygon([
                [-x, -y],
                [x, -y],
                [x, y],
                [m, y],
                [m, lip],
                [p, lip],
                [p, floor],
                [-p, floor],
                [-p, lip],
                [-m, lip],
                [-m, y],
                [-x, y],
            ])
        }
    ),
    profile!(
        heat_sink(width_mm = 48, base_mm = 3, fin_height_mm = 16, fin_mm = 2, fins = 8),
        "Heat sink with equally spaced fins flush with both outside edges.",
        {
            let pitch = (width_mm - fin_mm) / (fins - 1.);
            check(pitch > fin_mm, "fin thickness must leave a gap between fins")?;
            let (x, y) = (width_mm / 2., (base_mm + fin_height_mm) / 2.);
            let root = base_mm - y;
            let mut pts = vec![[-x, -y], [x, -y]];
            for i in 0..fins as usize {
                let right = x - pitch * i as f64;
                if i > 0 {
                    pts.extend([[right + pitch - fin_mm, root], [right, root]]);
                }
                pts.extend([[right, y], [right - fin_mm, y]]);
            }
            polygon(pts)
        }
    ),
];
