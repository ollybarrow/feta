use super::*;

const SURFACE: Color32 = Color32::from_rgb(29, 36, 40);
const FAINT: Color32 = Color32::from_rgb(179, 194, 194);

fn hit(ui: &Ui, rect: Rect, hint: &str, interactive: bool) -> bool {
    if !interactive {
        return false;
    }
    let response = ui
        .interact(rect, ui.id().with(hint), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(hint);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8., Color32::from_white_alpha(28));
    }
    response.clicked()
}

fn playback(ui: &Ui, c: Pos2, player: &mut Player, interactive: bool) {
    let p = ui.painter();
    if hit(
        ui,
        Rect::from_center_size(c, vec2(32., 32.)),
        "Play or pause  (Space)",
        interactive,
    ) {
        player.toggle();
    }
    if player.playing {
        for dx in [-4., 4.] {
            p.rect_filled(
                Rect::from_center_size(c + vec2(dx, 0.), vec2(4., 14.)),
                1.,
                PAPER,
            );
        }
    } else {
        p.add(Shape::convex_polygon(
            vec![c + vec2(-5., -8.), c + vec2(8., 0.), c + vec2(-5., 8.)],
            PAPER,
            Stroke::NONE,
        ));
    }
}

fn scrub(ui: &Ui, lane: Rect, player: &mut Player, interactive: bool) {
    let p = ui.painter();
    let mut hover = false;
    if interactive {
        let r = ui
            .interact(lane, ui.id().with("Replay time"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        hover = r.hovered() || r.dragged();
        if let Some(pt) = r.interact_pointer_pos() {
            player.progress = ((pt.x - lane.left()) / lane.width()).clamp(0., 1.);
            player.playing = false;
        }
    }
    let at = lane.lerp_inside(vec2(player.progress, 0.5));
    p.line_segment(
        [lane.left_center(), lane.right_center()],
        Stroke::new(3., Color32::from_white_alpha(58)),
    );
    p.line_segment([lane.left_center(), at], Stroke::new(3., MINT));
    p.circle_filled(at, if hover { 6. } else { 4. }, MINT);
}

pub(super) fn dock(
    ui: &Ui,
    r: Rect,
    player: &mut Player,
    scene: &Scene,
    total: usize,
    interactive: bool,
) {
    let c = r.center_bottom() - vec2(0., 45.);
    let rect = Rect::from_center_size(c, vec2(525., 48.));
    let p = ui.painter();
    for i in 1..8 {
        p.rect_filled(
            rect.expand(i as f32 * 1.35).translate(vec2(0., 4.)),
            14 + i,
            Color32::from_black_alpha(5),
        );
    }
    p.rect_filled(rect, 14., SURFACE);
    let at = |x| rect.left_center() + vec2(x, 0.);
    let button = |x| Rect::from_center_size(at(x), vec2(32., 32.));
    playback(ui, at(26.), player, interactive);
    let owners = &scene.owners;
    let n = owners.len().clamp(1, 4);
    for j in 0..n {
        let [red, green, blue] = owners
            .get(j)
            .map(|i| COLORS[i % COLORS.len()])
            .unwrap_or([151, 175, 192]);
        p.circle(
            at(72. + (j as f32 - (n - 1) as f32 / 2.) * 10.),
            6.5,
            Color32::from_rgb(red, green, blue),
            Stroke::new(1.5, SURFACE),
        );
    }
    let label = format!("{:>3} / {} parts", scene.sample.installed, total);
    p.text(
        at(104.),
        Align2::LEFT_CENTER,
        label,
        FontId::monospace(12.),
        PAPER,
    );
    scrub(
        ui,
        Rect::from_min_max(at(237.) - vec2(0., 15.), at(374.) + vec2(0., 15.)),
        player,
        interactive,
    );
    if hit(ui, button(408.), "Change replay speed", interactive) {
        player.speed = if player.speed >= 2. {
            0.5
        } else {
            player.speed * 2.
        };
    }
    p.text(
        at(408.),
        Align2::CENTER_CENTER,
        format!("{}×", player.speed),
        FontId::proportional(14.),
        PAPER,
    );
    if hit(ui, button(450.), "Toggle placement guides", interactive) {
        player.guides = !player.guides;
    }
    let shade = if player.guides { MINT } else { FAINT };
    let bbox = Rect::from_center_size(at(450.), vec2(15., 12.));
    p.rect_stroke(bbox, 1., Stroke::new(1.3, shade), StrokeKind::Middle);
    for pt in [
        bbox.left_top(),
        bbox.left_bottom(),
        bbox.right_top(),
        bbox.right_bottom(),
    ] {
        p.rect_filled(Rect::from_center_size(pt, vec2(3.6, 3.6)), 0., shade);
    }
    if hit(ui, button(495.), "Restart replay", interactive) {
        player.restart();
    }
    let center = at(495.);
    let points = (0..=25)
        .map(|i| center + Vec2::angled(-2.2 + i as f32 * 0.21) * 6.8)
        .collect();
    p.add(Shape::line(points, Stroke::new(1.8, PAPER)));
    p.add(Shape::convex_polygon(
        vec![
            center + vec2(-8., -2.),
            center + vec2(-7., -9.),
            center + vec2(-1., -3.),
        ],
        PAPER,
        Stroke::NONE,
    ));
}
