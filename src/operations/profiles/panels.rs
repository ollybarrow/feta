use super::*;

pub(super) const TOOLS: &[Spec] = &[
    profile!(
        flange(width_mm = 62, height_mm = 50, bore_mm = 28, pitch_u_mm = 48, pitch_v_mm = 36, hole_mm = 6),
        "Rectangular mounting flange with center bore and four holes on rectangular center pitches. Give diameters.",
        {
            let (w, h, b) = (width_mm, height_mm, bore_mm);
            let (u, v, d) = (pitch_u_mm, pitch_v_mm, hole_mm);
            check(b < w.min(h) && u + d < w && v + d < h, "all holes must clear the flange edges")?;
            check(u.min(v) > d && u.hypot(v) > b + d, "mounting holes must clear each other and the bore")?;
            let mut holes = vec![Circle([0., 0.], b / 2.)];
            for x in [-u / 2., u / 2.] {
                for y in [-v / 2., v / 2.] {
                    holes.push(Circle([x, y], d / 2.));
                }
            }
            Ok(Sketch { outline: Rectangle(w, h), holes })
        }
    ),
    profile!(
        honeycomb(rows = 3, columns = 5, cell_mm = 8, web_mm = 1.5, border_mm = 3),
        "Panel of staggered hexagonal voids. Cell width is across flats and web is the minimum gap between flats.",
        {
            let pitch = cell_mm + web_mm;
            let r = cell_mm / 3_f64.sqrt();
            let du = pitch * 3_f64.sqrt() / 2.;
            let u = (columns - 1.) * du;
            let v = (rows - 1.) * pitch + if columns > 1. { pitch / 2. } else { 0. };
            let mut holes = Vec::new();
            for i in 0..columns as usize {
                for j in 0..rows as usize {
                    let x = i as f64 * du - u / 2.;
                    let y = (j as f64 + 0.5 * (i % 2) as f64) * pitch - v / 2.;
                    holes.push(Polygon(
                        (0..6)
                            .map(|k| {
                                let [a, b] = polar(r, k as f64 * TAU / 6.);
                                [x + a, y + b]
                            })
                            .collect(),
                    ));
                }
            }
            Ok(Sketch {
                outline: Rectangle(u + 2. * (r + border_mm), v + cell_mm + 2. * border_mm),
                holes,
            })
        }
    ),
    profile!(
        vent(rows = 5, slot_length_mm = 38, slot_width_mm = 4, web_mm = 2, border_mm = 4),
        "Vent panel with parallel round-ended apertures. Slot length includes both ends.",
        {
            let span = (slot_length_mm - slot_width_mm) / 2.;
            check(span > 0., "slot length must exceed slot width")?;
            let pitch = slot_width_mm + web_mm;
            let v = (rows - 1.) * pitch;
            let holes = (0..rows as usize).map(|i| slot([0., pitch * i as f64 - v / 2.], span, slot_width_mm / 2.)).collect();
            Ok(Sketch {
                outline: Rectangle(slot_length_mm + 2. * border_mm, v + slot_width_mm + 2. * border_mm),
                holes,
            })
        }
    ),
    profile!(
        perforated_panel(rows = 4, columns = 6, hole_mm = 4, pitch_u_mm = 8, pitch_v_mm = 10, border_mm = 3),
        "Rectangular sheet with a drilled grid. Border is edge clearance beyond the outer holes.",
        {
            let (du, dv) = (pitch_u_mm, pitch_v_mm);
            check(du.min(dv) > hole_mm, "hole diameter must be smaller than both center pitches")?;
            let (u, v) = ((columns - 1.) * du, (rows - 1.) * dv);
            let mut holes = Vec::new();
            for i in 0..columns as usize {
                for j in 0..rows as usize {
                    holes.push(Circle([i as f64 * du - u / 2., j as f64 * dv - v / 2.], hole_mm / 2.));
                }
            }
            Ok(Sketch {
                outline: Rectangle(u + hole_mm + 2. * border_mm, v + hole_mm + 2. * border_mm),
                holes,
            })
        }
    ),
];
