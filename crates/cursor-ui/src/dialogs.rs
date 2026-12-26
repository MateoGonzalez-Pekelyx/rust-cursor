use crate::app::{App, View};
use crate::pages::library::packs_text;
use crate::theme;
use crate::widgets::{self, Icon};
use cursor_core::{format, packs, Role};
use eframe::egui::{self, FontId, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub enum Dialog {
    NewFolder {
        name: String,
        ids: Vec<String>,
    },
    RenameFolder {
        old: String,
        name: String,
    },
    DeleteFolder(String),
    RenamePack {
        id: String,
        name: String,
    },
    DeletePacks(Vec<String>),

    MoveTo(Vec<String>),

    AddTo {
        folder: String,
        ids: BTreeSet<String>,
        search: String,
    },

    PickCursor {
        pack: String,
        role: Role,
        search: String,
    },
}

fn each(app: &mut App, ids: &[String], change: impl Fn(&mut packs::Manifest)) {
    let failed = ids.iter().filter_map(|id| packs::edit(id, &change).err()).last();
    app.refresh();
    if let Some(e) = failed {
        app.error(e.to_string());
    }
}

pub fn move_to(app: &mut App, ids: &[String], folder: Option<&str>) {
    each(app, ids, |m| m.folder = folder.map(str::to_string));
    app.info(match folder {
        Some(f) => format!("Movido a «{f}»: {}", packs_text(ids.len())),
        None => format!("Fuera de carpeta: {}", packs_text(ids.len())),
    });
}

pub fn set_favorite(app: &mut App, ids: &[String], favorite: bool) {
    each(app, ids, |m| m.favorite = favorite);
}

fn delete_packs(app: &mut App, ids: &[String]) {
    let mut deleted = Vec::new();
    let mut failed = None;
    for id in ids {
        match packs::delete(id) {
            Ok(()) => deleted.push(id.clone()),
            Err(e) => failed = Some(e.to_string()),
        }
    }
    app.update_config(|c| {
        c.profiles.retain(|p| !deleted.contains(&p.pack));
        if c.active_pack.as_ref().is_some_and(|a| deleted.contains(a)) {
            c.active_pack = None;
        }
    });
    app.refresh();
    match failed {
        Some(e) => app.error(e),
        None => app.info(format!("Eliminado: {}", packs_text(deleted.len()))),
    }
}

fn members(app: &App, folder: &str) -> Vec<String> {
    app.packs
        .iter()
        .filter(|p| p.manifest.folder.as_deref() == Some(folder))
        .map(|p| p.id.clone())
        .collect()
}

fn confirm(app: &mut App, dialog: Dialog) {
    match dialog {
        Dialog::NewFolder { name, ids } => {
            let name = name.trim().to_string();
            let added = name.clone();
            app.save_config(|c| {
                if !c.folders.contains(&added) {
                    c.folders.push(added);
                }
            });
            if ids.is_empty() {
                app.view = View::Folder(name);
                app.selection.clear();
            } else {
                move_to(app, &ids, Some(&name));
            }
        }
        Dialog::RenameFolder { old, name } => {
            let name = name.trim().to_string();
            let ids = members(app, &old);
            each(app, &ids, |m| m.folder = Some(name.clone()));
            let (from, to) = (old.clone(), name.clone());
            app.save_config(|c| {
                c.folders.retain(|f| f != &from && f != &to);
                c.folders.push(to);
            });
            if app.view == View::Folder(old) {
                app.view = View::Folder(name);
            }
        }
        Dialog::DeleteFolder(name) => {
            let ids = members(app, &name);
            each(app, &ids, |m| m.folder = None);
            app.save_config(|c| c.folders.retain(|f| f != &name));
            if app.view == View::Folder(name) {
                app.view = View::All;
            }
            app.info("Carpeta eliminada; sus paquetes siguen en la biblioteca");
        }
        Dialog::RenamePack { id, name } => each(app, &[id], |m| m.name = name.trim().to_string()),
        Dialog::DeletePacks(ids) => delete_packs(app, &ids),
        Dialog::AddTo { folder, ids, .. } => {
            let ids: Vec<String> = ids.into_iter().collect();
            move_to(app, &ids, Some(&folder));
        }

        Dialog::MoveTo(_) | Dialog::PickCursor { .. } => {}
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialog.take() else {
        return;
    };
    dialog = match dialog {
        Dialog::MoveTo(ids) => return move_dialog(app, ctx, ids),
        Dialog::AddTo { folder, ids, search } => return add_dialog(app, ctx, folder, ids, search),
        Dialog::PickCursor { pack, role, search } => return pick_dialog(app, ctx, pack, role, search),
        other => other,
    };
    let (mut ok, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::new("dialog")).show(ctx, |ui| {
        ui.set_width(340.0);
        let (title, help, action, danger) = match &dialog {
            Dialog::NewFolder { .. } => (
                "Nueva carpeta",
                "Ordena tus cursores como quieras.".into(),
                "Crear",
                false,
            ),
            Dialog::RenameFolder { .. } => ("Renombrar carpeta", String::new(), "Guardar", false),
            Dialog::DeleteFolder(n) => {
                let help = format!("«{n}» desaparece, pero sus cursores se quedan en la biblioteca.");
                ("¿Eliminar carpeta?", help, "Eliminar", true)
            }
            Dialog::RenamePack { .. } => ("Renombrar paquete", String::new(), "Guardar", false),
            Dialog::MoveTo(_) | Dialog::AddTo { .. } | Dialog::PickCursor { .. } => return,
            Dialog::DeletePacks(ids) => {
                let help = format!("Se borrará del disco: {}. No se puede deshacer.", packs_text(ids.len()));
                ("¿Eliminar paquetes?", help, "Eliminar", true)
            }
        };
        ui.label(RichText::new(title).font(theme::bold(18.0)));
        if !help.is_empty() {
            ui.label(RichText::new(help).color(theme::TEXT_DIM));
        }
        let mut valid = true;
        if let Dialog::NewFolder { name, .. } | Dialog::RenameFolder { name, .. } | Dialog::RenamePack { name, .. } =
            &mut dialog
        {
            let edit = ui.add(
                egui::TextEdit::singleline(name)
                    .hint_text("Nombre")
                    .char_limit(40)
                    .desired_width(f32::INFINITY),
            );
            valid = !name.trim().is_empty();
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = valid;
            } else {
                edit.request_focus();
            }
        }
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = if danger {
                theme::primary(action).fill(theme::DANGER.gamma_multiply(0.8))
            } else {
                theme::primary(action)
            };
            ok |= ui.add_enabled(valid, button).clicked();
            cancel = ui.button("Cancelar").clicked();
        });
    });
    if ok {
        confirm(app, dialog);
    } else if !cancel && !modal.should_close() {
        app.dialog = Some(dialog);
    }
}

fn heading(ui: &mut egui::Ui, title: &str, help: &str) {
    ui.label(RichText::new(title).font(theme::bold(18.0)));
    ui.label(RichText::new(help).color(theme::TEXT_DIM));
}

fn row(ui: &mut egui::Ui, icon: Icon, label: &str, note: &str, marked: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
    let painter = ui.painter();
    let fill = if response.hovered() {
        theme::TILE
    } else {
        theme::CARD_HOVER
    };
    let border = if marked { theme::ACCENT } else { theme::BORDER };
    painter.rect(rect, 0.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    widgets::icon(painter, rect.left_center() + Vec2::new(24.0, 0.0), icon, theme::ACCENT);
    let at = rect.left_center() + Vec2::new(46.0, 0.0);
    painter.text(
        at,
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.0),
        theme::TEXT,
    );
    let at = rect.right_center() - Vec2::new(14.0, 0.0);
    painter.text(
        at,
        egui::Align2::RIGHT_CENTER,
        note,
        FontId::proportional(12.0),
        theme::TEXT_DIM,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn move_dialog(app: &mut App, ctx: &egui::Context, ids: Vec<String>) {
    let mut target: Option<Option<String>> = None;
    let (mut new, mut cancel) = (false, false);
    let selected: Vec<_> = app.packs.iter().filter(|p| ids.contains(&p.id)).collect();
    let modal = egui::Modal::new(egui::Id::new("move")).show(ctx, |ui| {
        ui.set_width(360.0);
        heading(ui, "Mover a carpeta", &packs_text(ids.len()));
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for name in app.folders() {
                let count = app
                    .packs
                    .iter()
                    .filter(|p| p.manifest.folder.as_ref() == Some(&name))
                    .count();
                let here = selected.iter().all(|p| p.manifest.folder.as_ref() == Some(&name));
                let note = if here {
                    "Ya están aquí".to_string()
                } else {
                    packs_text(count)
                };
                if row(ui, Icon::Folder, &name, &note, here) {
                    target = Some(Some(name.clone()));
                }
            }
            new = row(ui, Icon::Plus, "Crear carpeta nueva", "", false);
        });
        ui.horizontal(|ui| {
            if selected.iter().any(|p| p.manifest.folder.is_some()) && ui.button("Sacar de la carpeta").clicked() {
                target = Some(None);
            }
            cancel = ui.button("Cancelar").clicked();
        });
    });
    if new {
        app.dialog = Some(Dialog::NewFolder {
            name: String::new(),
            ids,
        });
    } else if let Some(folder) = target {
        move_to(app, &ids, folder.as_deref());
    } else if !cancel && !modal.should_close() {
        app.dialog = Some(Dialog::MoveTo(ids));
    }
}

fn add_dialog(app: &mut App, ctx: &egui::Context, folder: String, mut ids: BTreeSet<String>, mut search: String) {
    let (mut ok, mut cancel) = (false, false);
    let list: Vec<_> = app
        .packs
        .iter()
        .filter(|p| p.manifest.folder.as_ref() != Some(&folder))
        .filter(|p| p.manifest.name.to_lowercase().contains(&search.to_lowercase()))
        .cloned()
        .collect();
    let modal = egui::Modal::new(egui::Id::new("add")).show(ctx, |ui| {
        ui.set_width(420.0);
        heading(
            ui,
            &format!("Añadir a «{folder}»"),
            "Toca los paquetes que quieras meter",
        );
        ui.add(
            egui::TextEdit::singleline(&mut search)
                .hint_text("Buscar…")
                .desired_width(f32::INFINITY),
        );
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .auto_shrink(false)
            .show(ui, |ui| {
                for pack in &list {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                    let marked = ids.contains(&pack.id);
                    let fill = if marked {
                        theme::ACCENT.gamma_multiply(0.25)
                    } else {
                        theme::CARD_HOVER
                    };
                    ui.painter().rect_filled(rect, 0.0, fill);
                    if let Some(path) = pack.thumbnail() {
                        let at =
                            egui::Rect::from_center_size(rect.left_center() + Vec2::new(28.0, 0.0), Vec2::splat(32.0));
                        app.previews.paint(ui, &path, at);
                    }
                    let at = rect.left_center() + Vec2::new(56.0, 0.0);
                    let font = FontId::proportional(14.0);
                    ui.painter()
                        .text(at, egui::Align2::LEFT_CENTER, &pack.manifest.name, font, theme::TEXT);
                    if response.clicked() && !ids.remove(&pack.id) {
                        ids.insert(pack.id.clone());
                    }
                }
            });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = format!("Añadir {}", ids.len());
            ok = ui.add_enabled(!ids.is_empty(), theme::primary(&label)).clicked();
            cancel = ui.button("Cancelar").clicked();
        });
    });
    if ok {
        confirm(app, Dialog::AddTo { folder, ids, search });
    } else if !cancel && !modal.should_close() {
        app.dialog = Some(Dialog::AddTo { folder, ids, search });
    }
}

enum Choice {
    File(PathBuf),
    Windows,
}

fn replace(app: &mut App, pack: &str, role: Role, choice: &Choice) {
    let Some(original) = app.packs.iter().find(|p| p.id == pack).cloned() else {
        return;
    };
    let was_active = app.config.active_pack.as_ref() == Some(&original.id);
    let result = (|| {
        let data = match choice {
            Choice::File(path) => Some(format::read_limited(path, format::MAX_FILE_BYTES)?),
            Choice::Windows => None,
        };
        let own = matches!(original.manifest.source.as_str(), "mezcla" | "creado");
        let id = if own {
            original.id.clone()
        } else {
            packs::duplicate(&original.id, "mezcla")?
        };
        packs::set_role(&id, role, data.as_deref())?;
        Ok::<_, cursor_core::CoreError>(id)
    })();
    app.refresh();
    match result {
        Ok(id) => {
            let copied = id != original.id;
            app.select_only(id.clone());
            if was_active {
                app.apply_pack(id, app.size);
            }
            app.info(if copied {
                "Se creó una copia «mezcla»; el original queda igual"
            } else {
                "Cursor cambiado"
            });
        }
        Err(e) => app.error(e.to_string()),
    }
}

fn pick_dialog(app: &mut App, ctx: &egui::Context, pack: String, role: Role, mut search: String) {
    let mut choice = None;
    let mut cancel = false;
    let query = search.to_lowercase();
    let options: Vec<(String, PathBuf)> = app
        .packs
        .iter()
        .filter(|p| p.id != pack && p.manifest.name.to_lowercase().contains(&query))
        .filter_map(|p| Some((p.manifest.name.clone(), p.file(role)?)))
        .collect();
    let modal = egui::Modal::new(egui::Id::new("pick")).show(ctx, |ui| {
        ui.set_width(520.0);
        let help = "Pasa el ratón para probarlo y haz clic para usarlo";
        heading(ui, &format!("Cursor «{}»", role.label()), help);
        ui.add(
            egui::TextEdit::singleline(&mut search)
                .hint_text("Buscar paquete…")
                .desired_width(f32::INFINITY),
        );
        let size = app.size;
        egui::ScrollArea::vertical()
            .max_height(330.0)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (name, path) in &options {
                        let (rect, response) = ui.allocate_exact_size(Vec2::new(94.0, 92.0), Sense::click());
                        let fill = if response.hovered() {
                            theme::TILE
                        } else {
                            theme::CARD_HOVER
                        };
                        ui.painter().rect_filled(rect, 0.0, fill);
                        let at = egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 10.0), Vec2::splat(44.0));
                        app.previews.paint(ui, path, at);
                        let at = egui::pos2(rect.center().x, rect.bottom() - 13.0);
                        widgets::centered(
                            ui.painter(),
                            at,
                            86.0,
                            name,
                            FontId::proportional(11.0),
                            theme::TEXT_DIM,
                        );
                        if response.hovered() {
                            app.previews.follow_pointer(ui, path, size);
                        }
                        if response.clicked() {
                            choice = Some(Choice::File(path.clone()));
                        }
                    }
                });
                if options.is_empty() {
                    ui.label(RichText::new("No hay otros paquetes con este cursor.").color(theme::TEXT_DIM));
                }
            });
        ui.horizontal(|ui| {
            if ui.button("Desde un archivo .cur / .ani…").clicked() {
                let file = rfd::FileDialog::new().add_filter("Cursor", &["cur", "ani"]).pick_file();
                choice = file.map(Choice::File);
            }
            if ui.button("Usar el de Windows").clicked() {
                choice = Some(Choice::Windows);
            }
            cancel = ui.button("Cancelar").clicked();
        });
    });
    if let Some(choice) = choice {
        replace(app, &pack, role, &choice);
    } else if !cancel && !modal.should_close() {
        app.dialog = Some(Dialog::PickCursor { pack, role, search });
    }
}
