use super::{size_picker, title};
use crate::app::App;
use crate::theme;
use crate::widgets;
use cursor_core::ipc::Request;
use eframe::egui::{self, RichText};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    title(ui, "Ajustes", "Deja RustCursor a tu gusto");
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("General").font(theme::bold(16.0)));
            let mut start = app.config.start_with_windows;
            if widgets::toggle(ui, &mut start, "Iniciar con Windows", "Sin permisos de administrador") {
                app.update_config(|c| c.start_with_windows = start);
            }
            let mut hotkeys = app.config.hotkeys;
            let help = "Ctrl+Alt+Shift + R restaura, A reaplica, 1-3 cambian de perfil";
            if widgets::toggle(ui, &mut hotkeys, "Atajos globales", help) {
                app.update_config(|c| c.hotkeys = hotkeys);
            }
            ui.horizontal(|ui| {
                ui.label("Tamaño del cursor aplicado");
                let mut size = app.config.size;
                if size_picker(ui, "default-size", &mut size) {
                    app.size = size;
                    app.update_config(|c| c.size = size);
                }
            });
        });
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Catálogos JSON").font(theme::bold(16.0)));
            let mut remove = None;
            for (i, url) in app.config.catalogs.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button("Quitar").clicked() {
                        remove = Some(i);
                    }
                    ui.label(url);
                });
            }
            if let Some(i) = remove {
                app.explore = Default::default();
                app.update_config(|c| {
                    if i < c.catalogs.len() {
                        c.catalogs.remove(i);
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.new_catalog)
                        .hint_text("https://…/catalog.json o ruta local")
                        .desired_width(420.0),
                );
                if ui.button("Añadir").clicked() {
                    let url = app.new_catalog.trim().trim_matches('"').to_string();
                    if !url.is_empty() && !app.config.catalogs.contains(&url) {
                        app.new_catalog.clear();
                        app.update_config(|c| c.catalogs.push(url));
                    }
                }
            });
        });
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Ayuda").font(theme::bold(16.0)));
            ui.horizontal(|ui| {
                if ui.button("Comprobar que funciona").clicked() {
                    app.daemon(Request::GetStatus, "Todo en orden: el programa de fondo responde");
                }
                if ui.button("Abrir carpeta de datos").clicked() {
                    let opened = cursor_core::paths::root().map_err(|e| e.to_string()).and_then(|p| {
                        std::process::Command::new("explorer.exe")
                            .arg(p)
                            .spawn()
                            .map_err(|e| e.to_string())
                    });
                    if let Err(e) = opened {
                        app.error(e);
                    }
                }
            });
        });
    });
}
