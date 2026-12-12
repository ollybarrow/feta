use eframe::egui::{self, Color32, Margin, RichText, Ui};
pub const INK: Color32 = Color32::from_rgb(20, 44, 42);
pub const TEAL: Color32 = Color32::from_rgb(12, 108, 88);
pub const MINT: Color32 = Color32::from_rgb(130, 234, 195);
pub const PAPER: Color32 = Color32::from_rgb(249, 249, 246);
pub const CANVAS: Color32 = Color32::from_rgb(239, 237, 232);
pub const GRAY: Color32 = Color32::from_rgb(89, 102, 100);
pub const LINE: Color32 = Color32::from_rgb(217, 223, 219);
pub const RED: Color32 = Color32::from_rgb(169, 55, 45);

pub fn strip(fill: Color32, x: i8, y: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(x, y))
}
pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|s| {
        s.spacing.button_padding = egui::vec2(10., 6.);
        s.spacing.item_spacing = egui::vec2(7., 6.);
        s.spacing.interact_size.y = 28.;
        s.visuals.override_text_color = Some(INK);
        s.visuals.panel_fill = PAPER;
        s.visuals.selection.bg_fill = Color32::from_rgb(206, 238, 225);
        s.visuals.selection.stroke.color = TEAL;
        let w = &mut s.visuals.widgets;
        w.inactive.weak_bg_fill = Color32::from_rgb(234, 238, 234);
        w.hovered.weak_bg_fill = Color32::from_rgb(211, 229, 222);
        w.noninteractive.bg_stroke.color = LINE;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
    });
}
pub fn cap(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .size(11.5)
        .strong()
        .color(GRAY)
}
pub fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(Color32::WHITE).strong()).fill(TEAL))
        .clicked()
}
pub fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10., 12.), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.5, color);
}
