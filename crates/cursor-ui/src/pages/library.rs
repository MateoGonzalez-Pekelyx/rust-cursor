use super::{size_picker, title};
use crate::app::{App, Dragged, ListStyle, Page, SortBy, View};
use crate::dialogs::{self, Dialog};
use crate::theme;
use crate::widgets::{self, Icon};
use cursor_core::config::Profile;
use cursor_core::packs::Pack;
use cursor_core::Role;
use eframe::egui::{self, Align2, FontId, Key, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

const SORTS: [(SortBy, &str); 3] = [
    (SortBy::Name, "Nombre"),
    (SortBy::Recent, "Más recientes"),
    (SortBy::Favorite, "Favoritos primero"),
];
const STYLES: [(ListStyle, &str); 4] = [
    (ListStyle::Small, "Pequeños"),
    (ListStyle::Medium, "Medianos"),
    (ListStyle::Large, "Grandes"),
    (ListStyle::Details, "Detalles"),
];

enum Action {
    Click(String, Modifiers),
    Toggle(String),
    Apply(String),
    Favorite(Vec<String>, bool),
    Duplicate(String),
    Ask(Dialog),
    SelectAll,
    Clear,
}

pub fn packs_text(n: usize) -> String {
    format!("{n} {}", if n == 1 { "paquete" } else { "paquetes" })
}

fn visible(app: &App) -> Vec<usize> {
    let query = app.search.to_lowercase();
    let mut list: Vec<(usize, &Pack)> = app
        .packs
        .iter()
        .enumerate()
        .filter(|(_, p)| match &app.view {
            View::All => true,
            View::Favorites => p.manifest.favorite,
            View::Folder(f) => p.manifest.folder.as_ref() == Some(f),
        })
        .filter(|(_, p)| p.manifest.name.to_lowercase().contains(&query))
        .collect();
    match app.sort {
        SortBy::Name => {}
        SortBy::Recent => list.sort_by_key(|(_, p)| std::cmp::Reverse(app.added.get(&p.id).copied())),
        SortBy::Favorite => list.sort_by_key(|(_, p)| !p.manifest.favorite),
    }
    list.into_iter().map(|(i, _)| i).collect()
}

fn targets(app: &App, id: &str) -> Vec<String> {
    if app.selection.contains(id) {
        app.selection.iter().cloned().collect()
    } else {
        vec![id.to_string()]
    }
}

fn metrics(style: ListStyle) -> (f32, f32) {
    match style {
        ListStyle::Small => (30.0, 46.0),
        ListStyle::Medium | ListStyle::Details => (42.0, 62.0),
        ListStyle::Large => (64.0, 84.0),
    }
}

fn body_height(width: f32) -> f32 {
    let per_row = ((width - 24.0 + 6.0) / 60.0).floor().max(1.0);
    let rows = (Role::ALL.len() as f32 / per_row).ceil();
    rows * 44.0 + (rows - 1.0) * 6.0 + 6.0 + 3.0 * 30.0 + 2.0 * 6.0 + 16.0
}

fn list_row(app: &mut App, ui: &mut egui::Ui, index: usize, action: &mut Option<Action>) {
    let Some(pack) = app.packs.get(index).cloned() else {
        return;
    };
    let style = app.list_style;
    let (thumb_side, head_h) = metrics(style);
    let id = pack.id.clone();
    let selected = app.selection.contains(&id);
    let open = app.expanded.as_ref() == Some(&id);
    let active = app.config.active_pack.as_ref() == Some(&id);
    let favorite = pack.manifest.favorite;
    let width = ui.available_width();
    let total = head_h + if open { body_height(width) } else { 0.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, total), Sense::click_and_drag());
    let fill = if selected {
        theme::ACCENT.gamma_multiply(0.16)
    } else if response.hovered() {
        theme::CARD_HOVER
    } else {
        theme::CARD
    };
    let border = if selected { theme::ACCENT } else { theme::BORDER };
    ui.painter()
        .rect(rect, 0.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    let head = Rect::from_min_size(rect.min, Vec2::new(width, head_h));
    let mid = head.center().y;
    let thumb = Rect::from_center_size(
        egui::pos2(head.left() + 10.0 + thumb_side / 2.0, mid),
        Vec2::splat(thumb_side),
    );
    ui.painter().rect_filled(thumb, 0.0, theme::TILE);
    if let Some(path) = pack.thumbnail() {
        app.previews.paint(ui, &path, thumb.shrink(thumb_side * 0.1));
    }
    let left = thumb.right() + 12.0;
    let folder = pack.manifest.folder.clone().unwrap_or_else(|| "Sin carpeta".into());
    let count = format!("{} cursores", pack.manifest.files.len());
    let details = style == ListStyle::Details && width >= 760.0;
    let painter = ui.painter();
    painter.text(
        egui::pos2(left, mid - 10.0),
        Align2::LEFT_CENTER,
        &pack.manifest.name,
        theme::bold(14.0),
        theme::TEXT,
    );
    if details {
        let at = |dx: f32| egui::pos2(head.right() - dx, mid);
        let dim = FontId::proportional(12.0);
        painter.text(at(480.0), Align2::LEFT_CENTER, &folder, dim.clone(), theme::TEXT_DIM);
        painter.text(at(300.0), Align2::LEFT_CENTER, &count, dim.clone(), theme::TEXT_DIM);
        if active {
            painter.text(at(160.0), Align2::LEFT_CENTER, "● En uso", dim, theme::OK);
        }
    } else {
        let note = format!("{folder} · {count}");
        painter.text(
            egui::pos2(left, mid + 12.0),
            Align2::LEFT_CENTER,
            note,
            FontId::proportional(12.0),
            theme::TEXT_DIM,
        );
        if active {
            painter.text(
                egui::pos2(head.right() - 96.0, mid),
                Align2::RIGHT_CENTER,
                "● En uso",
                FontId::proportional(12.0),
                theme::OK,
            );
        }
    }
    let star_at = egui::pos2(head.right() - 58.0, mid);
    let star_hit = ui
        .interact(
            Rect::from_center_size(star_at, Vec2::splat(26.0)),
            response.id.with("star"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    widgets::star(
        ui.painter(),
        star_at,
        7.5,
        favorite,
        if favorite { theme::STAR } else { theme::TEXT_DIM },
    );
    let c = egui::pos2(head.right() - 24.0, mid);
    let chevron = if open {
        [
            c + Vec2::new(-5.0, 2.5),
            c + Vec2::new(0.0, -2.5),
            c + Vec2::new(5.0, 2.5),
        ]
    } else {
        [
            c + Vec2::new(-5.0, -2.5),
            c + Vec2::new(0.0, 2.5),
            c + Vec2::new(5.0, -2.5),
        ]
    };
    ui.painter().add(egui::Shape::line(
        chevron.to_vec(),
        Stroke::new(1.5_f32, theme::TEXT_DIM),
    ));

    if star_hit.clicked() {
        *action = Some(Action::Favorite(vec![id.clone()], !favorite));
    } else if response.double_clicked() {
        *action = Some(Action::Apply(id.clone()));
    } else if response.clicked() {
        app.expanded = if open { None } else { Some(id.clone()) };
        *action = Some(Action::Click(id.clone(), ui.input(|i| i.modifiers)));
    }
    if response.drag_started() {
        response.dnd_set_drag_payload(Dragged(targets(app, &id)));
    }

    if open {
        let body = Rect::from_min_max(
            egui::pos2(rect.left() + 12.0, head.bottom() + 4.0),
            rect.right_bottom() - Vec2::new(12.0, 10.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            ui.horizontal_wrapped(|ui| {
                for role in Role::ALL {
                    let (cell, hit) = ui.allocate_exact_size(Vec2::new(54.0, 44.0), Sense::click());
                    let hovered = hit.hovered() && app.dialog.is_none();
                    ui.painter().rect_filled(cell, 0.0, theme::TILE);
                    if hovered {
                        ui.painter()
                            .rect_stroke(cell, 0.0, Stroke::new(1.5_f32, theme::ACCENT), StrokeKind::Inside);
                    }
                    if let Some(path) = pack.file(role) {
                        app.previews
                            .paint(ui, &path, Rect::from_center_size(cell.center(), Vec2::splat(30.0)));
                        if hovered {
                            app.previews.follow_pointer(ui, &path, app.size);
                        }
                    } else {
                        ui.painter().text(
                            cell.center(),
                            Align2::CENTER_CENTER,
                            "Windows",
                            FontId::proportional(9.0),
                            theme::TEXT_DIM,
                        );
                    }
                    if hit.clicked() {
                        app.dialog = Some(Dialog::PickCursor {
                            pack: pack.id.clone(),
                            role,
                            search: String::new(),
                        });
                    }
                    hit.on_hover_text(role.label());
                }
            });
            ui.horizontal(|ui| {
                if ui.add(theme::primary("Aplicar cursor")).clicked() {
                    *action = Some(Action::Apply(id.clone()));
                }
                ui.label("Tamaño");
                size_picker(ui, "row-size", &mut app.size);
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile_name)
                        .hint_text("Guardar como perfil…")
                        .desired_width(240.0),
                );
                if ui.button("Guardar").clicked() && !app.profile_name.trim().is_empty() {
                    let profile = Profile {
                        name: app.profile_name.trim().to_string(),
                        pack: pack.id.clone(),
                        size: app.size,
                    };
                    app.profile_name.clear();
                    app.update_config(|c| {
                        c.profiles.retain(|p| p.name != profile.name);
                        c.profiles.push(profile);
                    });
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Mover a carpeta…").clicked() {
                    *action = Some(Action::Ask(Dialog::MoveTo(vec![id.clone()])));
                }
                if ui.button("Renombrar…").clicked() {
                    let name = pack.manifest.name.clone();
                    *action = Some(Action::Ask(Dialog::RenamePack { id: id.clone(), name }));
                }
                if ui.button("Duplicar").clicked() {
                    *action = Some(Action::Duplicate(id.clone()));
                }
                if ui.button(RichText::new("Eliminar").color(theme::DANGER)).clicked() {
                    *action = Some(Action::Ask(Dialog::DeletePacks(vec![id.clone()])));
                }
            });
        });
    }
}

fn run(app: &mut App, action: Action, order: &[String]) {
    match action {
        Action::Toggle(id) => {
            if !app.selection.remove(&id) {
                app.selection.insert(id.clone());
            }
            app.anchor = Some(id);
        }
        Action::Click(id, m) if m.command => run(app, Action::Toggle(id), order),
        Action::Click(id, m) if m.shift => {
            let find = |x: &str| order.iter().position(|o| o == x);
            match (app.anchor.as_deref().and_then(find), find(&id)) {
                (Some(a), Some(b)) => {
                    let range = order.get(a.min(b)..=a.max(b)).unwrap_or_default();
                    app.selection.extend(range.iter().cloned());
                }
                _ => app.select_only(id),
            }
        }
        Action::Click(id, _) => app.select_only(id),
        Action::Apply(id) => {
            app.select_only(id.clone());
            app.apply_pack(id, app.size);
        }
        Action::Favorite(ids, value) => dialogs::set_favorite(app, &ids, value),
        Action::Duplicate(id) => match cursor_core::packs::duplicate(&id, "copia") {
            Ok(new) => {
                app.refresh();
                app.select_only(new);
                app.info("Paquete duplicado");
            }
            Err(e) => app.error(e.to_string()),
        },
        Action::Ask(dialog) => app.dialog = Some(dialog),
        Action::SelectAll => app.selection = order.iter().cloned().collect(),
        Action::Clear => app.selection.clear(),
    }
}

fn keyboard(app: &mut App, ctx: &egui::Context, order: &[String]) {
    if app.dialog.is_some() || ctx.wants_keyboard_input() {
        return;
    }
    let (all, escape, delete, rename) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::COMMAND, Key::A),
            i.consume_key(Modifiers::NONE, Key::Escape),
            i.consume_key(Modifiers::NONE, Key::Delete),
            i.consume_key(Modifiers::NONE, Key::F2),
        )
    });
    if all {
        app.selection = order.iter().cloned().collect();
    }
    if escape {
        app.selection.clear();
    }
    if delete && !app.selection.is_empty() {
        app.dialog = Some(Dialog::DeletePacks(app.selection.iter().cloned().collect()));
    }
    if rename && app.selection.len() == 1 {
        let pack = app.packs.iter().find(|p| app.selection.contains(&p.id));
        app.dialog = pack.map(|p| Dialog::RenamePack {
            id: p.id.clone(),
            name: p.manifest.name.clone(),
        });
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let shown = visible(app);
    let order: Vec<String> = shown
        .iter()
        .filter_map(|&i| app.packs.get(i))
        .map(|p| p.id.clone())
        .collect();
    keyboard(app, ui.ctx(), &order);
    let heading = match &app.view {
        View::All => "Biblioteca".to_string(),
        View::Favorites => "Favoritos".to_string(),
        View::Folder(f) => f.clone(),
    };
    let subtitle = format!(
        "{} · doble clic para aplicar, arrastra para ordenar en carpetas",
        packs_text(shown.len())
    );
    if app.view != View::All {
        let back = RichText::new("‹ Biblioteca").color(theme::TEXT_DIM);
        if ui.add(egui::Button::new(back).frame(false)).clicked() {
            app.view = View::All;
            app.selection.clear();
        }
    }
    title(ui, &heading, &subtitle);
    ui.horizontal(|ui| {
        let search = egui::TextEdit::singleline(&mut app.search)
            .hint_text("Buscar en tu biblioteca…")
            .margin(egui::Margin::symmetric(12, 8))
            .desired_width((ui.available_width() - 470.0).max(140.0));
        ui.add(search);
        match &app.view {
            View::Folder(folder) => {
                if ui.add(theme::primary("+ Añadir cursores")).clicked() {
                    let folder = folder.clone();
                    app.dialog = Some(Dialog::AddTo {
                        folder,
                        ids: Default::default(),
                        search: String::new(),
                    });
                }
            }
            _ => {
                if ui.add(theme::primary("+ Nueva carpeta")).clicked() {
                    app.dialog = Some(Dialog::NewFolder {
                        name: String::new(),
                        ids: Vec::new(),
                    });
                }
            }
        }
        ui.menu_button("Ver como", |ui| {
            for (style, label) in STYLES {
                if ui.selectable_label(app.list_style == style, label).clicked() {
                    app.list_style = style;
                    ui.close();
                }
            }
        });
        let current = SORTS.iter().find(|s| s.0 == app.sort).map_or("", |s| s.1);
        egui::ComboBox::from_id_salt("library-sort")
            .width(170.0)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (sort, label) in SORTS {
                    ui.selectable_value(&mut app.sort, sort, label);
                }
            });
    });
    profiles(app, ui);
    if app.view == View::All && app.search.is_empty() {
        folder_tiles(app, ui);
    }
    ui.add_space(4.0);
    if shown.is_empty() {
        empty(app, ui);
        return;
    }
    let mut action = None;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        for &i in &shown {
            list_row(app, ui, i, &mut action);
        }

        let space = Vec2::new(ui.available_width(), ui.available_height().max(90.0));
        if ui.allocate_response(space, Sense::click()).clicked() {
            app.selection.clear();
        }
    });
    if app.selection.len() > 1 {
        bulk_bar(app, ui, &mut action);
    }
    if let Some(action) = action {
        run(app, action, &order);
    }
}

fn folder_tiles(app: &mut App, ui: &mut egui::Ui) {
    let folders = app.folders();
    if folders.is_empty() {
        return;
    }
    let mut open = None;
    let mut dropped = None;
    let height = if folders.len() > 4 { 124.0 } else { 62.0 };
    egui::ScrollArea::vertical()
        .id_salt("folder-tiles")
        .max_height(height)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for name in folders {
                    let count = app
                        .packs
                        .iter()
                        .filter(|p| p.manifest.folder.as_ref() == Some(&name))
                        .count();
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(188.0, 52.0), Sense::click());
                    let target = response.dnd_hover_payload::<Dragged>().is_some();
                    let fill = if response.hovered() || target {
                        theme::CARD_HOVER
                    } else {
                        theme::CARD
                    };
                    let border = if target { theme::ACCENT } else { theme::BORDER };
                    ui.painter()
                        .rect(rect, 0.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
                    widgets::icon(
                        ui.painter(),
                        rect.left_center() + Vec2::new(24.0, 0.0),
                        Icon::Folder,
                        theme::ACCENT,
                    );
                    let font = theme::bold(14.0);
                    let at = egui::pos2(rect.left() + 114.0, rect.center().y - 8.0);
                    widgets::centered(ui.painter(), at, 130.0, &name, font, theme::TEXT);
                    let at = at + Vec2::new(0.0, 18.0);
                    let font = FontId::proportional(11.0);
                    widgets::centered(ui.painter(), at, 130.0, &packs_text(count), font, theme::TEXT_DIM);
                    if let Some(drag) = response.dnd_release_payload::<Dragged>() {
                        dropped = Some((drag.0.clone(), name.clone()));
                    }
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some(name);
                    }
                }
            });
        });
    if let Some((ids, folder)) = dropped {
        dialogs::move_to(app, &ids, Some(&folder));
    }
    if let Some(name) = open {
        app.view = View::Folder(name);
        app.selection.clear();
    }
}

fn empty(app: &mut App, ui: &mut egui::Ui) {
    let (head, help) = match &app.view {
        _ if !app.search.is_empty() => ("Sin resultados", "Prueba con otro nombre."),
        View::Favorites => (
            "Aún no tienes favoritos",
            "Toca la estrella de un paquete para guardarlo aquí.",
        ),
        View::Folder(_) => (
            "Carpeta vacía",
            "Usa «Añadir cursores», o arrástralos desde la biblioteca.",
        ),
        View::All => (
            "Tu biblioteca está vacía",
            "Elige un diseño en la galería o importa los tuyos.",
        ),
    };
    ui.vertical_centered(|ui| {
        ui.add_space(70.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
        ui.painter().rect_filled(
            egui::Rect::from_center_size(rect.center(), Vec2::splat(76.0)),
            0.0,
            theme::CARD,
        );
        let kind = match app.view {
            View::Favorites => Icon::Star,
            View::Folder(_) => Icon::Folder,
            View::All => Icon::Library,
        };
        widgets::icon(ui.painter(), rect.center(), kind, theme::ACCENT);
        ui.label(RichText::new(head).font(theme::bold(20.0)));
        ui.label(RichText::new(help).color(theme::TEXT_DIM));
        ui.add_space(10.0);
        if app.packs.is_empty() {
            if ui.add(theme::primary("Explorar diseños")).clicked() {
                app.page = Page::Explore;
            }
            if ui.button("Importar archivos").clicked() {
                app.page = Page::Import;
            }
        }
    });
}

fn bulk_bar(app: &App, ui: &egui::Ui, action: &mut Option<Action>) {
    let ids: Vec<String> = app.selection.iter().cloned().collect();
    let center = ui.max_rect().center().x - ui.ctx().content_rect().center().x;
    let mut all = false;
    let mut none = false;
    egui::Area::new(egui::Id::new("bulk"))
        .order(egui::Order::Middle)
        .anchor(Align2::CENTER_BOTTOM, [center, -22.0])
        .show(ui.ctx(), |ui| {
            let frame = theme::card()
                .inner_margin(10)
                .stroke(Stroke::new(1.0_f32, theme::ACCENT));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} seleccionados", ids.len())).font(theme::bold(14.0)));
                    ui.separator();
                    if ui.add(theme::primary("Mover a carpeta…")).clicked() {
                        *action = Some(Action::Ask(Dialog::MoveTo(ids.clone())));
                    }
                    if ui.button("Favorito").clicked() {
                        *action = Some(Action::Favorite(ids.clone(), true));
                    }
                    if ui.button(RichText::new("Eliminar").color(theme::DANGER)).clicked() {
                        *action = Some(Action::Ask(Dialog::DeletePacks(ids.clone())));
                    }
                    ui.separator();
                    all = ui.button("Todos").clicked();
                    none = ui.button("Cancelar").clicked();
                });
            });
        });
    if all {
        *action = Some(Action::SelectAll);
    }
    if none {
        *action = Some(Action::Clear);
    }
}

fn profiles(app: &mut App, ui: &mut egui::Ui) {
    if app.config.profiles.is_empty() {
        return;
    }
    let mut apply = None;
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Perfiles").color(theme::TEXT_DIM));
        for (i, p) in app.config.profiles.iter().enumerate() {
            let button = ui
                .button(&p.name)
                .on_hover_text("Clic: aplicar · clic derecho: eliminar");
            if button.clicked() {
                apply = Some(p.clone());
            }
            button.context_menu(|ui| {
                if ui.button("Eliminar perfil").clicked() {
                    remove = Some(i);
                    ui.close();
                }
            });
        }
    });
    if let Some(p) = apply {
        app.size = p.size;
        app.select_only(p.pack.clone());
        app.apply_pack(p.pack, p.size);
    }
    if let Some(i) = remove {
        app.update_config(|c| {
            if i < c.profiles.len() {
                c.profiles.remove(i);
            }
        });
    }
}
