pub mod create;
pub mod explore;
pub mod import;
pub mod library;
pub mod settings;

use eframe::egui::{self, RichText};

pub fn title(ui: &mut egui::Ui, text: &str, subtitle: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(RichText::new(text).font(crate::theme::bold(28.0)));
    ui.label(RichText::new(subtitle).color(crate::theme::TEXT_DIM));
    ui.add_space(14.0);
    ui.spacing_mut().item_spacing.y = 10.0;
}

pub const SIZES: [u32; 7] = [0, 32, 48, 64, 96, 128, 256];

pub fn size_label(size: u32) -> String {
    if size == 0 {
        "Automático".into()
    } else {
        format!("{size} px")
    }
}

pub fn size_picker(ui: &mut egui::Ui, id: &str, size: &mut u32) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(size_label(*size))
        .show_ui(ui, |ui| {
            for s in SIZES {
                changed |= ui.selectable_value(size, s, size_label(s)).changed();
            }
        });
    changed
}
