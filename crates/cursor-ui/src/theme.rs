use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Vec2};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(14, 15, 17);
pub const SIDEBAR: Color32 = Color32::from_rgb(11, 12, 14);
pub const CARD: Color32 = Color32::from_rgb(22, 24, 28);
pub const CARD_HOVER: Color32 = Color32::from_rgb(29, 32, 38);

pub const TILE: Color32 = Color32::from_rgb(34, 38, 45);
pub const BORDER: Color32 = Color32::from_rgb(38, 42, 49);

pub const ACCENT: Color32 = Color32::from_rgb(232, 100, 58);
pub const TEXT: Color32 = Color32::from_rgb(230, 232, 235);
pub const TEXT_DIM: Color32 = Color32::from_rgb(139, 145, 156);
pub const DANGER: Color32 = Color32::from_rgb(255, 105, 120);
pub const OK: Color32 = Color32::from_rgb(82, 214, 150);
pub const STAR: Color32 = Color32::from_rgb(255, 196, 87);

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map_or_else(|| std::path::PathBuf::from("C:\\Windows"), std::path::PathBuf::from)
        .join("Fonts");
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold = fallback.clone();
    let mut regular = fallback;
    for (name, file, list) in [
        ("segoe", "segoeui.ttf", &mut regular),
        ("segoe-bold", "seguisb.ttf", &mut bold),
    ] {
        if let Some(data) = std::fs::read(dir.join(file))
            .ok()
            .filter(|d| d.starts_with(&[0, 1, 0, 0]))
        {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(data)));
            list.insert(0, name.into());
        }
    }
    fonts.families.insert(FontFamily::Proportional, regular);
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.menu_margin = egui::Margin::same(8);
    style.interaction.selectable_labels = false;
    use egui::TextStyle::{Body, Button, Small};
    for (kind, size) in [(Body, 14.0), (Button, 14.0), (Small, 12.0)] {
        style.text_styles.insert(kind, FontId::proportional(size));
    }
    let v = &mut style.visuals;
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.extreme_bg_color = Color32::from_rgb(22, 24, 32);
    v.override_text_color = None;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    let radius = CornerRadius::ZERO;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = radius;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.weak_bg_fill = CARD_HOVER;
    v.widgets.inactive.bg_fill = CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = TILE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.6));
    ctx.set_style(style);
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(18)
}

pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT)
}
