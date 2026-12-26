mod gallery;

use super::title;
use crate::app::App;
use crate::theme;
use cursor_core::sources::{self, CatalogSource, CursorSource, Download, GitHubSource, RemotePack};
use eframe::egui::{self, RichText};
use std::sync::Arc;

#[derive(Default)]
pub struct ExploreState {
    gallery: gallery::State,
    others: bool,
    query: String,
    source: usize,
    results: Vec<RemotePack>,

    downloads: Option<(String, Vec<Download>)>,
    loaded: bool,
}

fn source(app: &App, index: usize) -> Arc<dyn CursorSource> {
    match index.checked_sub(1).and_then(|i| app.config.catalogs.get(i)) {
        Some(url) => Arc::new(CatalogSource { location: url.clone() }),
        None => Arc::new(GitHubSource),
    }
}

fn search(app: &mut App) {
    let src = source(app, app.explore.source);
    let query = app.explore.query.clone();
    app.explore.loaded = true;
    app.explore.downloads = None;
    app.spawn(
        move || src.search(&query).map_err(|e| e.to_string()),
        |app, result| match result {
            Ok(list) => {
                app.info(format!("{} resultado(s)", list.len()));
                app.explore.results = list;
            }
            Err(e) => app.error(e),
        },
    );
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    title(ui, "Explorar", "Más de mil temas de la comunidad, sin cuentas ni Steam");
    ui.horizontal(|ui| {
        ui.selectable_value(&mut app.explore.others, false, "Galería");
        ui.selectable_value(&mut app.explore.others, true, "GitHub y catálogos");
    });
    ui.separator();
    if app.explore.others {
        repositories(app, ui);
    } else {
        gallery::show(app, ui);
    }
}

fn repositories(app: &mut App, ui: &mut egui::Ui) {
    let mut run = !app.explore.loaded;
    ui.horizontal(|ui| {
        let names: Vec<String> = std::iter::once("GitHub".to_string())
            .chain(app.config.catalogs.iter().cloned())
            .collect();
        let current = names
            .get(app.explore.source)
            .cloned()
            .unwrap_or_else(|| "GitHub".into());
        let short: String = current
            .chars()
            .rev()
            .take(28)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        egui::ComboBox::from_id_salt("source")
            .selected_text(short)
            .show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate() {
                    run |= ui.selectable_value(&mut app.explore.source, i, n).changed();
                }
            });
        let edit = ui.add(egui::TextEdit::singleline(&mut app.explore.query).hint_text("bibata, breeze, macos…"));
        run |= edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        run |= ui.add(theme::primary("Buscar")).clicked();
    });
    if run {
        search(app);
    }
    let mut list = None;
    let mut install = None;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for pack in &app.explore.results {
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&pack.name).size(16.0).strong());
                    ui.label(RichText::new(format!("{} · {}", pack.author, pack.license)).color(theme::TEXT_DIM));
                });
                ui.label(&pack.description);
                match &app.explore.downloads {
                    Some((key, files)) if key == &pack.key => {
                        for d in files {
                            ui.horizontal(|ui| {
                                if ui.add_enabled(app.busy == 0, theme::primary("Instalar")).clicked() {
                                    install = Some((d.clone(), pack.key.clone()));
                                }
                                ui.label(&d.label);
                                if d.sha256.is_some() {
                                    ui.label(RichText::new("SHA-256").color(theme::OK).size(10.0));
                                }
                            });
                        }
                    }
                    _ => {
                        if ui.button("Ver descargas").clicked() {
                            list = Some(pack.clone());
                        }
                    }
                }
            });
        }
    });
    if let Some(pack) = list {
        let src = source(app, app.explore.source);
        app.spawn(
            move || {
                src.downloads(&pack)
                    .map(|d| (pack.key.clone(), d))
                    .map_err(|e| e.to_string())
            },
            |app, result| match result {
                Ok(found) => app.explore.downloads = Some(found),
                Err(e) => app.error(e),
            },
        );
    }
    if let Some((download, from)) = install {
        app.info(format!("Descargando {}…", download.label));
        app.spawn(
            move || sources::install(&download, &from).map_err(|e| e.to_string()),
            App::report,
        );
    }
}
