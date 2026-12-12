use super::*;

// A sparse drafting grid around the margins. Leave the model surface clear.
pub(super) fn grid(p: &Painter, r: Rect, t: f32) {
    let fade = 1. - motion::ease((t - 0.77) / 0.115);
    if fade <= 0. {
        return;
    }
    let m = r.center();
    for x in -(r.width() / 48.) as i32..=(r.width() / 48.) as i32 {
        for y in -(r.height() / 48.) as i32..=(r.height() / 48.) as i32 {
            let pt = m + vec2(x as f32 * 24., y as f32 * 24.);
            if pt.y < r.top() + 83. || pt.y > r.bottom() - 88. {
                continue;
            }
            let d = (pt - m).abs() / r.size();
            let outer = motion::ease((d.x.max(d.y) - 0.31) / 0.13);
            let alpha = fade * (outer.max(1. - motion::ease(t * 5.))) * 0.24;
            if alpha > 0.01 {
                p.circle_filled(pt, 0.82, INK.gamma_multiply(alpha));
            }
        }
    }
}

fn mark(p: &Painter, o: Pos2) {
    let face = |v: [[f32; 2]; 4], c| {
        p.add(Shape::convex_polygon(
            v.map(|[x, y]| o + vec2(x, y)).to_vec(),
            c,
            Stroke::NONE,
        ));
    };
    face(
        [[0., 9.], [16., 0.], [32., 9.], [16., 18.]],
        Color32::from_rgb(46, 186, 154),
    );
    face([[0., 11.], [15., 19.5], [15., 37.], [0., 28.5]], INK);
    face([[17., 19.5], [32., 11.], [32., 28.5], [17., 37.]], TEAL);
    p.circle_filled(o + vec2(21., 23.), 2.1, INK);
    p.circle_filled(o + vec2(27., 26.), 2.55, INK);
}

pub(super) fn heading(ui: &Ui, name: &str, label: &str, r: Rect) {
    let p = ui.painter();
    let origin = r.min + vec2(26., 24.);
    mark(p, origin);
    let start = origin + vec2(47., 0.);
    p.text(
        start - vec2(0., 3.),
        Align2::LEFT_TOP,
        "FETA   /   SWARM REPLAY",
        FontId::monospace(11.),
        TEAL,
    );
    let display = if name.chars().count() > 46 {
        format!("{}…", name.chars().take(45).collect::<String>())
    } else {
        name.to_string()
    };
    let end = p
        .text(
            start + vec2(0., 12.),
            Align2::LEFT_TOP,
            display,
            FontId::proportional(21.),
            INK,
        )
        .right();
    if end < r.right() - 355. {
        let center = pos2(end + 17., start.y + 25.);
        p.vline(
            center.x,
            center.y - 8. ..=center.y + 8.,
            Stroke::new(1., INK.gamma_multiply(0.28)),
        );
        p.text(
            center + vec2(17., 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.),
            GRAY,
        );
    }
}

pub(super) fn back(ui: &mut Ui, r: Rect) -> bool {
    let b = Rect::from_min_size(r.right_top() + vec2(-159., 24.), vec2(132., 34.));
    let response = ui
        .interact(b, ui.id().with("close replay"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Return to Studio  (Esc)");
    let p = ui.painter();
    p.rect(
        b,
        17.,
        if response.hovered() {
            Color32::WHITE
        } else {
            Color32::from_white_alpha(148)
        },
        Stroke::new(1., INK.gamma_multiply(0.12)),
        StrokeKind::Inside,
    );
    p.text(
        b.center() + vec2(8., 0.),
        Align2::CENTER_CENTER,
        "Back to Studio",
        FontId::proportional(13.),
        INK,
    );
    let at = b.left_center() + vec2(20., 0.);
    p.add(Shape::line(
        vec![at + vec2(3., -4.), at - vec2(1., 0.), at + vec2(3., 4.)],
        Stroke::new(1.6, INK),
    ));
    response.clicked()
}
