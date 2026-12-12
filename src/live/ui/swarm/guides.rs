use super::{
    motion::{ease, Pointer},
    *,
};
use std::collections::HashSet;

const BLUE: Color32 = Color32::from_rgb(31, 128, 242);

fn pointer(p: &Painter, at: Pos2, color: Color32, scale: f32) {
    // Two triangles meet at the notch of the small multiplayer arrow.
    let a = at;
    let b = at + vec2(5.1, 17.2) * scale;
    let c = at + vec2(8.2, 9.9) * scale;
    let d = at + vec2(15.8, 7.5) * scale;
    let edge = vec![a, b, c, d, a];
    let alpha = color.a();
    let shadow = Color32::from_black_alpha(alpha / 4);
    p.add(Shape::line(
        edge.iter().map(|v| *v + vec2(0., 1.)).collect(),
        Stroke::new(3., shadow),
    ));
    for tri in [[a, b, c], [a, c, d]] {
        p.add(Shape::convex_polygon(
            tri.to_vec(),
            color,
            Stroke::new(0.6, color),
        ));
    }
    p.add(Shape::line(
        edge,
        Stroke::new(1.3, Color32::from_white_alpha(alpha)),
    ));
}

fn bounds(scene: &Scene, r: Rect, point: &Pointer) -> Rect {
    let mut b = Rect::NOTHING;
    for i in 0..8 {
        let corner = std::array::from_fn(|j| {
            let sign = if i & (1 << j) == 0 { -0.5 } else { 0.5 };
            point.anchor[j] + sign * point.extent[j]
        });
        let [u, v] = scene.projection.project(corner);
        b.extend_with(r.lerp_inside(vec2(u, v)));
    }
    b.expand(1.5)
}

fn handle_box(p: &Painter, b: Rect, alpha: f32, full: bool) {
    let color = BLUE.gamma_multiply(alpha);
    p.rect_stroke(b, 0., Stroke::new(1., color), StrokeKind::Middle);
    for pt in [
        b.left_top(),
        b.left_bottom(),
        b.right_top(),
        b.right_bottom(),
    ] {
        let size = if full { 5. } else { 3. };
        p.rect(
            Rect::from_center_size(pt, Vec2::splat(size)),
            0.,
            Color32::WHITE.gamma_multiply(alpha),
            Stroke::new(1., color),
            StrokeKind::Inside,
        );
    }
}

fn tag(p: &Painter, at: Pos2, text: &str, color: Color32, busy: &mut Vec<Rect>, dim: bool) -> bool {
    let font = if dim {
        FontId::monospace(10.)
    } else {
        FontId::proportional(12.5)
    };
    let label = p.layout_no_wrap(text.into(), font, Color32::WHITE);
    let sz = label.size() + if dim { vec2(9., 4.) } else { vec2(15., 7.) };
    let r = if dim {
        Rect::from_center_size(at, sz)
    } else {
        Rect::from_min_size(at, sz)
    };
    if busy.iter().any(|b| b.intersects(r)) || !p.clip_rect().contains_rect(r) {
        return false;
    }
    busy.push(r.expand(4.));
    p.rect_filled(
        r.translate(vec2(0., 1.5)),
        4.,
        Color32::from_black_alpha(color.a() / 7),
    );
    p.rect_filled(r, if dim { 2. } else { 5. }, color);
    p.galley_with_override_text_color(
        r.center() - label.size() * 0.5,
        label,
        Color32::from_white_alpha(color.a()),
    );
    true
}

fn location(s: &Scene, r: Rect, step: &Pointer, end: Pos2) -> Pos2 {
    let angle = step.track as f32 * 2.4;
    let dir = Vec2::angled(angle);
    let start = step
        .from
        .map(|pt| {
            let [u, v] = s.projection.project(pt);
            r.lerp_inside(vec2(u, v))
        })
        .unwrap_or(r.center() + dir * r.size() * 0.52);
    let k = ease(step.phase / 0.3);
    let arch = dir.rot90() * ((end - start).length() * 0.16).min(80.);
    start.lerp(end, k) + arch * (4. * k * (1. - k))
}

pub(super) fn overlay(p: &Painter, r: Rect, scene: &Scene, frame: &Frame, guides: bool, t: f32) {
    let p = p.with_clip_rect(r.shrink2(vec2(8., 8.)));
    let mut busy = vec![
        Rect::from_min_size(r.min, vec2(346., 86.)),
        Rect::from_center_size(r.center_bottom(), vec2(524., 160.)),
    ];
    let mut named = HashSet::new();
    let mut cursors = vec![];
    let mut labels = vec![];
    let mut count = 0;
    for step in &scene.sample.pointers {
        let k = step.phase;
        let opacity = ease(t / 0.03) * ease((0.889 - t) * 18.);
        let key = step.owner;
        let [red, green, blue] = key
            .map(|i| COLORS[i % COLORS.len()])
            .unwrap_or([96, 111, 139]);
        let color = Color32::from_rgb(red, green, blue).gamma_multiply(opacity);
        let b = bounds(scene, r, step);
        let at = location(scene, r, step, b.center());
        if !at.is_finite() {
            continue;
        }
        let strength = ease((k - 0.14) / 0.15) * ease((0.95 - k) / 0.14) * opacity;
        if guides && strength > 0.02 && b.intersects(r) {
            let full = b.width().max(b.height()) > 38. && count < 4;
            let w = Rect::from_center_size(b.center(), b.size() * ease((k - 0.135) / 0.19));
            if full && count < 2 {
                let l = Stroke::new(0.8, BLUE.gamma_multiply(0.38 * strength));
                p.hline(r.x_range(), w.top(), l);
                p.vline(w.left(), r.y_range(), l);
            }
            handle_box(&p, w, strength * if full { 0.95 } else { 0.58 }, full);
            if full {
                count += 1;
                let mm = step.extent.iter().copied().fold(0., f32::max) * 1000.;
                labels.push((
                    w.center_bottom() + vec2(0., 12.),
                    format!("{mm:.1} mm"),
                    BLUE.gamma_multiply(strength),
                ));
            }
        }
        cursors.push((
            at,
            color,
            key,
            1. - 0.18 * ease((k - 0.2) * 9.) * ease((0.49 - k) * 8.),
        ));
    }
    for &(at, color, key, _) in &cursors {
        if let Some((i, name)) = key.and_then(|i| frame.owners.get(i).map(|s| (i, s))) {
            let tint = color.to_srgba_unmultiplied();
            let badge = Color32::from_rgba_unmultiplied(
                (tint[0] as f32 * 0.8) as u8,
                (tint[1] as f32 * 0.8) as u8,
                (tint[2] as f32 * 0.8) as u8,
                tint[3],
            );
            if !named.contains(&i) && tag(&p, at + vec2(12., 14.), name, badge, &mut busy, false) {
                named.insert(i);
            }
        }
    }
    for (at, label, color) in labels {
        tag(&p, at, &label, color, &mut busy, true);
    }
    for (at, color, _, scale) in cursors {
        pointer(&p, at, color, scale);
    }
}
