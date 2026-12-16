use super::*;

pub(super) const TOOLS: &[Spec] = &[
    profile!(
        rounded_slot(length_mm = 36, width_mm = 8),
        "Horizontal capsule cutout with semicircular ends. Length includes both ends.",
        {
            check(length_mm > width_mm, "length must exceed width")?;
            solid(slot([0., 0.], (length_mm - width_mm) / 2., width_mm / 2.))
        }
    ),
    profile!(
        keyhole(head_mm = 12, neck_mm = 6, spacing_mm = 16),
        "Keyhole centered on the head, with a rounded neck along positive V. Give diameters and center spacing.",
        {
            let (r, w) = (head_mm / 2., neck_mm / 2.);
            check(w < r && spacing_mm > r, "neck must be narrower than head and its center beyond the head")?;
            let a = (w / r).acos();
            let mut pts = arc([0., 0.], r, PI - a, TAU + a);
            pts.extend(arc([0., spacing_mm], w, 0., PI));
            polygon(pts)
        }
    ),
    profile!(
        arch(span_mm = 40, leg_mm = 24, wall_mm = 3),
        "Open-bottom semicircular arch with parallel legs. Span is clear width and origin is at springline.",
        {
            let (r, h) = (span_mm / 2., leg_mm);
            let outer = r + wall_mm;
            let mut pts = arc([0., 0.], outer, 0., PI);
            pts.extend([[-outer, -h], [-r, -h]]);
            pts.extend(arc([0., 0.], r, PI, 0.));
            pts.extend([[r, -h], [outer, -h]]);
            polygon(pts)
        }
    ),
    profile!(
        rounded_rectangle(width_mm = 60, height_mm = 30, radius_mm = 5),
        "Rectangle with four equal, tangent corner rounds sampled as chords.",
        {
            let r = radius_mm;
            let (x, y) = (width_mm / 2. - r, height_mm / 2. - r);
            check(x > 0. && y > 0., "diameter of each round must fit both dimensions")?;
            let mut pts = Vec::new();
            for (i, center) in [[x, y], [-x, y], [-x, -y], [x, -y]].into_iter().enumerate() {
                let a = i as f64 * FRAC_PI_2;
                pts.extend(arc(center, r, a, a + FRAC_PI_2));
            }
            polygon(pts)
        }
    ),
    profile!(ellipse(width_mm = 32, height_mm = 18), "Axis-aligned ellipse sampled at 96 angles. Give full diameters.", {
        let pts: Vec<_> = (0..96)
            .map(|i| {
                let a = TAU * i as f64 / 96.;
                [width_mm / 2. * a.cos(), height_mm / 2. * a.sin()]
            })
            .collect();
        polygon(pts)
    }),
    profile!(
        d_shaft(diameter_mm = 8, flat_depth_mm = 1),
        "D-shaft centered on the original round with a flat cut from positive U.",
        {
            let r = diameter_mm / 2.;
            check(flat_depth_mm < r, "flat must leave the shaft axis inside the profile")?;
            let a = (1. - flat_depth_mm / r).acos();
            polygon(arc([0., 0.], r, a, TAU - a))
        }
    ),
    profile!(
        keyed_bore(outer_mm = 36, bore_mm = 16, key_width_mm = 5, key_depth_mm = 2),
        "Round hub with a rectangular keyway extending radially from the bore toward positive U. Give diameters.",
        {
            let (outer, r, w) = (outer_mm / 2., bore_mm / 2., key_width_mm / 2.);
            let end = r + key_depth_mm;
            check(w < r && end.hypot(w) < outer, "key must fit across bore and leave material at both outer corners")?;
            let a = (w / r).asin();
            let mut pts = arc([0., 0.], r, a, TAU - a);
            pts.extend([[end, -w], [end, w]]);
            Ok(Sketch {
                outline: Circle([0., 0.], outer),
                holes: vec![Polygon(pts)],
            })
        }
    ),
    profile!(
        sector(inner_radius_mm = 20, outer_radius_mm = 30, sweep_deg = 120),
        "Annular sector swept counterclockwise from positive U with radial ends.",
        {
            check(inner_radius_mm < outer_radius_mm, "inner radius must be smaller than outer radius")?;
            solid(sector(inner_radius_mm, outer_radius_mm, 0., sweep_deg.to_radians()))
        }
    ),
    profile!(
        regular_polygon(sides = 6, across_flats_mm = 12),
        "Regular polygon with a flat facing positive U. Across flats means twice the apothem.",
        {
            let step = TAU / sides;
            let r = across_flats_mm / 2. / (step / 2.).cos();
            let pts: Vec<_> = (0..sides as usize).map(|i| polar(r, (i as f64 + 0.5) * step)).collect();
            polygon(pts)
        }
    ),
    profile!(
        gasket(length_mm = 64, width_mm = 36, wall_mm = 3),
        "Obround gasket with a uniform sealing band. Length and width are outside dimensions.",
        {
            let (half_span, r) = ((length_mm - width_mm) / 2., width_mm / 2.);
            check(half_span > 0. && r > wall_mm, "length must exceed width and band must leave an opening")?;
            Ok(Sketch {
                outline: slot([0., 0.], half_span, r),
                holes: vec![slot([0., 0.], half_span, r - wall_mm)],
            })
        }
    ),
    profile!(
        eye_lug(head_mm = 20, bore_mm = 8, base_width_mm = 34, base_height_mm = 5, center_height_mm = 24),
        "Round-ended lug with a through eye and wider flat base. Origin is the eye center. Head and bore are diameters.",
        {
            let (r, x, h) = (head_mm / 2., base_width_mm / 2., center_height_mm);
            let shoulder = base_height_mm - h;
            check(
                bore_mm < head_mm * (PI / ARC_STEPS).cos() && r < x && shoulder < -bore_mm / 2.,
                "bore must fit inside the sampled head and clear the wider base",
            )?;
            let mut pts = arc([0., 0.], r, 0., PI);
            pts.extend([[-r, shoulder], [-x, shoulder], [-x, -h], [x, -h], [x, shoulder], [r, shoulder]]);
            Ok(Sketch {
                outline: Polygon(pts),
                holes: vec![Circle([0., 0.], bore_mm / 2.)],
            })
        }
    ),
    profile!(
        gusset(width_mm = 60, height_mm = 45, inset_mm = 6, hole_mm = 5),
        "Right triangular gusset with a mounting hole inset from midpoint of each leg. Origin at the right angle.",
        {
            let (w, h, d, r) = (width_mm, height_mm, inset_mm, hole_mm / 2.);
            let centers = [[w / 2., d], [d, h / 2.]];
            for [x, y] in centers {
                check(x.min(y) > r && w * h - x * h - y * w > r * w.hypot(h), "mounting holes must clear all three edges")?;
            }
            check((w / 2. - d).hypot(h / 2. - d) > hole_mm, "mounting holes overlap")?;
            Ok(Sketch {
                outline: Polygon(vec![[0., 0.], [w, 0.], [0., h]]),
                holes: centers.map(|c| Circle(c, r)).into(),
            })
        }
    ),
    profile!(
        arc_slot(radius_mm = 28, width_mm = 8, sweep_deg = 96),
        "Curved adjustment slot with round caps. Centerline runs counterclockwise from positive U.",
        {
            let (r, w, a) = (radius_mm, width_mm / 2., sweep_deg.to_radians());
            check(
                w < r && (a <= PI || r * (a / 2.).sin() > w),
                "width must leave a positive inside radius and distinct end caps",
            )?;
            let mut pts = arc([0., 0.], r + w, 0., a);
            pts.extend(arc(polar(r, a), w, a, a + PI).into_iter().skip(1));
            pts.extend(arc([0., 0.], r - w, a, 0.).into_iter().skip(1));
            pts.extend(arc([r, 0.], w, PI, TAU).into_iter().skip(1));
            pts.pop(); // automatically closed by the sketch
            polygon(pts)
        }
    ),
];
