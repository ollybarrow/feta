use super::*;

pub(super) const TOOLS: &[Spec] = &[
    profile!(
        spoked_wheel(outer_mm = 80, rim_mm = 5, hub_mm = 26, bore_mm = 12, spokes = 6, spoke_angle_deg = 12),
        "Wheel with radial spokes of constant angular width. Outer, hub and bore dimensions are diameters.",
        {
            let (r, hub) = (outer_mm / 2., hub_mm / 2.);
            let pitch = TAU / spokes;
            let half = spoke_angle_deg.to_radians() / 2.;
            check(2. * half < pitch, "spoke angle must be smaller than angular pitch")?;
            // Allow for the inscribed chords at the inside of each sector.
            check(
                r - rim_mm > hub && hub * (PI / ARC_STEPS).cos() > bore_mm / 2.,
                "rim, hub and bore must leave space for separate cutouts",
            )?;
            let mut holes = vec![Circle([0., 0.], bore_mm / 2.)];
            for i in 0..spokes as usize {
                let a = i as f64 * pitch;
                holes.push(sector(hub, r - rim_mm, a + half, a + pitch - half));
            }
            Ok(Sketch {
                outline: Circle([0., 0.], r),
                holes,
            })
        }
    ),
    profile!(
        involute_gear(teeth = 24, module_mm = 2, bore_mm = 10),
        "Sampled 20 degree spur gear with standard full depth teeth and straight, unfilleted roots for layout.",
        {
            let pitch = module_mm * teeth / 2.;
            let base = pitch * 20_f64.to_radians().cos();
            let root = pitch - 1.25 * module_mm;
            let tip = pitch + module_mm;
            let step = TAU / teeth;
            check(bore_mm / 2. < root * (step / 2.).cos(), "bore must clear the tooth roots")?;
            // inv(alpha) = tan(alpha) - alpha. Each tooth spans half a pitch
            // at the pitch circle and narrows toward its tip. Below the base
            // circle use radial extensions, with no cutter-specific root fillet.
            let inv = |r: f64| {
                let alpha = (base / r).min(1.).acos();
                alpha.tan() - alpha
            };
            let mut pts = Vec::new();
            for i in 0..teeth as usize {
                let mid = i as f64 * step;
                let first = root.max(base);
                let flank = |j: usize, side: f64| {
                    let r = first + (tip - first) * j as f64 / 4.;
                    polar(r, mid + side * (step / 4. + inv(pitch) - inv(r)))
                };
                let edge = step / 4. + inv(pitch) - inv(root);
                if root < base {
                    pts.push(polar(root, mid - edge));
                }
                pts.extend((0..=4).map(|j| flank(j, -1.)));
                pts.push(polar(tip, mid));
                pts.extend((0..=4).rev().map(|j| flank(j, 1.)));
                if root < base {
                    pts.push(polar(root, mid + edge));
                }
                pts.push(polar(root, mid + step / 2.));
            }
            Ok(Sketch {
                outline: Polygon(pts),
                holes: vec![Circle([0., 0.], bore_mm / 2.)],
            })
        }
    ),
    profile!(
        rack(rack_teeth = 10, module_mm = 2, backing_mm = 6),
        "Straight 20 degree gear rack with pitch line on U. Backing is measured below the roots.",
        {
            let pitch = PI * module_mm;
            let slope = 20_f64.to_radians().tan();
            let tip = module_mm;
            let root = -1.25 * module_mm;
            let (a, b) = (pitch / 4. - tip * slope, pitch / 4. - root * slope);
            let x = rack_teeth * pitch / 2.;
            let mut pts = vec![[-x, root - backing_mm], [x, root - backing_mm], [x, root]];
            for i in 0..rack_teeth as usize {
                let u = x - (i as f64 + 0.5) * pitch;
                pts.extend([[u + b, root], [u + a, tip], [u - a, tip], [u - b, root]]);
            }
            pts.push([-x, root]);
            polygon(pts)
        }
    ),
    profile!(
        spiral(inner_radius_mm = 8, pitch_mm = 4, width_mm = 2, turns = 3),
        "Archimedean spiral strip with constant radial width. Pitch is radial increase per turn.",
        {
            check(width_mm < pitch_mm, "strip width must leave a gap between turns")?;
            let steps = 60 * turns as usize;
            let edge = |i: usize, delta: f64| {
                let t = i as f64 / 60.;
                polar(inner_radius_mm + pitch_mm * t + delta, t * TAU)
            };
            let mut pts: Vec<_> = (0..=steps).map(|i| edge(i, width_mm)).collect();
            pts.extend((0..=steps).rev().map(|i| edge(i, 0.)));
            polygon(pts)
        }
    ),
    profile!(
        finger_joint(fingers = 5, finger_mm = 8, pitch_mm = 16, depth_mm = 12, web_mm = 18, clearance_mm = 0.2),
        "Tileable panel with tabs on top and mating sockets below. Clearance applies per side and at socket bottoms.",
        {
            let (n, t) = (fingers as usize, finger_mm / 2.);
            let slot = t + clearance_mm;
            check(2. * slot < pitch_mm, "pitch must leave a gap between sockets")?;
            let x = pitch_mm * fingers / 2.;
            let y = web_mm / 2.;
            let low = -y - depth_mm - clearance_mm;
            let mut pts = vec![[-x, low]];
            for i in 0..n {
                let u = (i as f64 + 0.5) * pitch_mm - x;
                pts.extend([[u - slot, low], [u - slot, -y], [u + slot, -y], [u + slot, low]]);
            }
            pts.extend([[x, low], [x, y]]);
            for i in (0..n).rev() {
                let u = (i as f64 + 0.5) * pitch_mm - x;
                pts.extend([[u + t, y], [u + t, y + depth_mm], [u - t, y + depth_mm], [u - t, y]]);
            }
            pts.push([-x, y]);
            polygon(pts)
        }
    ),
];
