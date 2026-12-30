use super::title;
use crate::app::App;
use crate::theme;
use crate::widgets::{self, Icon};
use cursor_core::sources;
use eframe::egui::{self, RichText};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    title(ui, "Importar", "Trae los cursores que ya tienes en tu PC o en internet");
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(26.0);
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(64.0), egui::Sense::hover());
            ui.painter().rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(64.0)),
                0.0,
                theme::ACCENT.gamma_multiply(0.22),
            );
            widgets::icon(ui.painter(), rect.center(), Icon::Import, theme::TEXT);
            ui.label(RichText::new("Arrastra tus archivos aquí").font(theme::bold(20.0)));
            ui.label(
                RichText::new("Paquetes de RustCursor, ZIP, temas de Linux (.tar.*), .inf, .cur y .ani")
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(10.0);
            let wide = egui::vec2(220.0, 36.0);
            if ui.add(theme::primary("Abrir archivos…").min_size(wide)).clicked() {
                let files = rfd::FileDialog::new()
                    .add_filter(
                        "Cursores",
                        &["zip", "cur", "ani", "inf", "gz", "xz", "bz2", "tgz", "txz", "tbz2"],
                    )
                    .pick_files();
                app.import_paths(files.unwrap_or_default());
            }
            if ui.add(egui::Button::new("Abrir carpeta…").min_size(wide)).clicked() {
                app.import_paths(rfd::FileDialog::new().pick_folder().into_iter().collect());
            }
            ui.add_space(26.0);
        });
    });
    ui.add_space(8.0);
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Descargar desde un enlace").font(theme::bold(15.0)));
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.import_url)
                    .hint_text("Pega un enlace https directo (.zip, .tar.*, .cur, .ani)")
                    .desired_width(420.0),
            );
            let ready = app.busy == 0 && app.import_url.trim().starts_with("https://");
            if ui.add_enabled(ready, theme::primary("Descargar")).clicked() {
                let url = app.import_url.clone();
                app.info("Descargando…");
                app.spawn(
                    move || sources::install_url(&url).map_err(|e| e.to_string()),
                    App::report,
                );
            }
        });
    });
}
