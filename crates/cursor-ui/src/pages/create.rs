use super::title;
use crate::app::{App, Page, View};
use crate::preview::Anim;
use crate::theme;
use crate::widgets::{self, Icon};
use cursor_core::convert::{self, SourceFrame};
use cursor_core::format::Frame;
use cursor_core::{packs, Role};
use eframe::egui::{self, Align2, FontId, Rect, RichText, Sense, Stroke, StrokeKind, TextureOptions, Vec2};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

struct Slot {
    source: Arc<Vec<SourceFrame>>,
    hot: (u32, u32),

    anim: Option<Anim>,
}

pub struct CreateState {
    slots: BTreeMap<Role, Slot>,
    role: Role,
    size: u32,
    name: String,
}

impl Default for CreateState {
    fn default() -> Self {
        Self {
            slots: BTreeMap::new(),
            role: Role::Normal,
            size: 32,
            name: "Mi paquete".into(),
        }
    }
}

fn default_hotspot(role: Role, size: u32) -> (u32, u32) {
    match role {
        Role::Normal | Role::AppStarting => (0, 0),
        Role::Hand => (size / 3, 0),
        Role::Up => (size / 2, 0),
        _ => (size / 2, size / 2),
    }
}

pub fn open(app: &mut App, path: PathBuf) {
    let role = app.create.role;
    app.spawn(
        move || convert::load(&path).map_err(|e| e.to_string()),
        move |app, result| match result {
            Ok(frames) => {
                let hot = default_hotspot(role, app.create.size);
                let slot = Slot {
                    source: Arc::new(frames),
                    hot,
                    anim: None,
                };
                app.create.slots.insert(role, slot);
                app.info(format!("Imagen puesta en «{}»", role.label()));
            }
            Err(e) => app.error(e),
        },
    );
}

fn pick(app: &mut App) {
    if let Some(path) = rfd::FileDialog::new().add_filter("Imagen", &["png", "gif"]).pick_file() {
        open(app, path);
    }
}

fn next_empty(state: &CreateState) -> Option<Role> {
    let start = Role::ALL.iter().position(|r| *r == state.role).unwrap_or(0);
    Role::ALL
        .into_iter()
        .cycle()
        .skip(start + 1)
        .take(Role::ALL.len())
        .find(|r| !state.slots.contains_key(r))
}

fn ensure_anim<'a>(slot: &'a mut Slot, ctx: &egui::Context, role: Role, size: u32) -> &'a Anim {
    let Slot { source, hot, anim } = slot;
    anim.get_or_insert_with(|| {
        let frames: Vec<Frame> = source
            .iter()
            .map(|f| Frame {
                bitmap: convert::render(&f.image, size, *hot),
                delay_ms: f.delay_ms,
            })
            .collect();
        Anim::from_frames(ctx, &format!("slot-{role:?}"), &frames, TextureOptions::LINEAR)
    })
}

fn slots(app: &mut App, ui: &mut egui::Ui) {
    let size = app.create.size;
    let gap = 8.0;
    let tile = Vec2::new(
        (ui.available_width() - gap * 2.0) / 3.0,
        ((ui.available_height() - gap * 4.0) / 5.0).clamp(62.0, 130.0),
    );
    egui::Grid::new("slots")
        .num_columns(3)
        .spacing([gap, gap])
        .min_col_width(tile.x)
        .show(ui, |ui| {
            for (i, role) in Role::ALL.into_iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(tile, Sense::click());
                let current = app.create.role == role;
                let fill = if response.hovered() {
                    theme::TILE
                } else {
                    theme::CARD_HOVER
                };
                let border = if current { theme::ACCENT } else { theme::BORDER };
                let width = if current { 2.0_f32 } else { 1.0 };
                ui.painter()
                    .rect(rect, 0.0, fill, Stroke::new(width, border), StrokeKind::Inside);
                let center = rect.center() - Vec2::new(0.0, 9.0);
                match app.create.slots.get_mut(&role) {
                    Some(slot) => {
                        let side = (tile.y - 32.0).min(48.0);
                        let at = Rect::from_center_size(center, Vec2::splat(side));
                        ensure_anim(slot, ui.ctx(), role, size).paint(ui, at);
                        ui.painter().rect_filled(
                            Rect::from_center_size(rect.right_top() + Vec2::new(-10.0, 10.0), Vec2::splat(8.0)),
                            0.0,
                            theme::OK,
                        );
                    }
                    None => widgets::icon(ui.painter(), center, Icon::Plus, theme::TEXT_DIM),
                }
                let at = egui::pos2(rect.center().x, rect.bottom() - 17.0);
                let color = if current { theme::TEXT } else { theme::TEXT_DIM };
                widgets::title(
                    ui.painter(),
                    at,
                    tile.x - 6.0,
                    role.label(),
                    FontId::proportional(11.0),
                    color,
                );
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.create.role = role;
                }
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
}

fn editor(app: &mut App, ui: &mut egui::Ui) {
    let role = app.create.role;
    let size = app.create.size;
    ui.vertical_centered(|ui| ui.label(RichText::new(role.label()).font(theme::bold(20.0))));
    let side = ui.available_width().min(ui.available_height() - 80.0).max(120.0);

    ui.add_space(((ui.available_height() - side - 80.0) / 2.0).max(0.0));
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), side), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::splat(side));
    let response = ui.interact(rect, ui.id().with("canvas"), Sense::click_and_drag());
    let cell = side / 8.0;
    for i in 0..64 {
        let (x, y) = (i % 8, i / 8);
        let color = if (x + y) % 2 == 0 { theme::BG } else { theme::CARD_HOVER };
        let min = rect.min + Vec2::new(x as f32, y as f32) * cell;
        ui.painter()
            .rect_filled(Rect::from_min_size(min, Vec2::splat(cell)), 0.0, color);
    }
    let Some(slot) = app.create.slots.get_mut(&role) else {
        ui.painter().rect_filled(rect, 0.0, theme::BG);
        let c = rect.center();
        ui.painter().rect_filled(
            egui::Rect::from_center_size(c - Vec2::new(0.0, 36.0), Vec2::splat(60.0)),
            0.0,
            theme::ACCENT.gamma_multiply(0.3),
        );
        widgets::icon(ui.painter(), c - Vec2::new(0.0, 36.0), Icon::Import, theme::TEXT);
        let at = c + Vec2::new(0.0, 16.0);
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            "Elegir imagen",
            theme::bold(16.0),
            theme::TEXT,
        );
        let at = c + Vec2::new(0.0, 40.0);
        let font = FontId::proportional(12.0);
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            "PNG o GIF · o arrástrala",
            font,
            theme::TEXT_DIM,
        );
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            pick(app);
        }
        return;
    };
    ensure_anim(slot, ui.ctx(), role, size).paint(ui, rect);
    let zoom = side / size as f32;
    if let Some(pos) = response.interact_pointer_pos() {
        let p = (pos - rect.min) / zoom;
        let hot = ((p.x.max(0.0) as u32).min(size - 1), (p.y.max(0.0) as u32).min(size - 1));
        if hot != slot.hot {
            slot.hot = hot;
            slot.anim = None;
        }
    }
    let c = rect.min + Vec2::new(slot.hot.0 as f32 + 0.5, slot.hot.1 as f32 + 0.5) * zoom;
    let stroke = Stroke::new(1.5_f32, theme::DANGER);
    ui.painter()
        .line_segment([c - Vec2::new(12.0, 0.0), c + Vec2::new(12.0, 0.0)], stroke);
    ui.painter()
        .line_segment([c - Vec2::new(0.0, 12.0), c + Vec2::new(0.0, 12.0)], stroke);
    ui.painter().rect_stroke(
        Rect::from_center_size(c, Vec2::splat(10.0)),
        0.0,
        stroke,
        StrokeKind::Middle,
    );
    ui.vertical_centered(|ui| {
        ui.small(RichText::new("Toca la imagen para mover el punto de clic (cruz roja)").color(theme::TEXT_DIM));
    });

    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - 250.0) / 2.0).max(0.0));
        if ui.button("Cambiar…").clicked() {
            pick(app);
        }
        if ui.button("Quitar").clicked() {
            app.create.slots.remove(&role);
        }
        if ui.button("Exportar…").clicked() {
            export_file(app, role);
        }
    });
}

fn options(app: &mut App, ui: &mut egui::Ui) {
    let wide = ui.available_width();
    ui.label(RichText::new("Nombre del paquete").color(theme::TEXT_DIM));
    ui.add(egui::TextEdit::singleline(&mut app.create.name).desired_width(f32::INFINITY));
    let name = app.create.name.trim();
    if app.packs.iter().any(|p| p.manifest.name == name) {
        ui.small(RichText::new("Ya existe: se actualizarán sus cursores").color(theme::STAR));
    }
    ui.label(RichText::new("Tamaño").color(theme::TEXT_DIM));
    ui.horizontal(|ui| {
        let each = (wide - ui.spacing().item_spacing.x * 2.0) / 3.0;
        for s in [32, 48, 64] {
            let button = egui::Button::selectable(app.create.size == s, format!("{s} px"));
            if ui.add_sized([each, 30.0], button).clicked() && s != app.create.size {
                let old = app.create.size;
                for slot in app.create.slots.values_mut() {
                    slot.hot = (slot.hot.0 * s / old, slot.hot.1 * s / old);
                    slot.anim = None;
                }
                app.create.size = s;
            }
        }
    });

    ui.label(RichText::new("Pruébalo").color(theme::TEXT_DIM));
    let height = (ui.available_height() - 170.0).max(70.0);
    let (pad, response) = ui.allocate_exact_size(Vec2::new(wide, height), Sense::hover());
    ui.painter().rect_filled(pad, 0.0, theme::TILE);
    let (role, size) = (app.create.role, app.create.size);
    let note = match app.create.slots.get_mut(&role) {
        Some(slot) if response.hovered() => {
            ensure_anim(slot, ui.ctx(), role, size).follow_pointer(ui.ctx(), size);
            None
        }
        Some(_) => Some("Pasa el ratón por aquí"),
        None => Some("Primero elige una imagen"),
    };
    if let Some(note) = note {
        let font = FontId::proportional(12.0);
        ui.painter()
            .text(pad.center(), Align2::CENTER_CENTER, note, font, theme::TEXT_DIM);
    }

    let done = app.create.slots.len();
    let total = Role::ALL.len();
    ui.add(
        egui::ProgressBar::new(done as f32 / total as f32)
            .desired_height(8.0)
            .fill(theme::ACCENT),
    );
    ui.small(RichText::new(format!("{done} de {total} apariencias")).color(theme::TEXT_DIM));
    match next_empty(&app.create) {
        Some(next) => {
            let button = egui::Button::new("Siguiente vacía ›");
            if ui.add_sized([wide, 32.0], button).on_hover_text(next.label()).clicked() {
                app.create.role = next;
            }
        }
        None => {
            ui.add_sized(
                [wide, 32.0],
                egui::Label::new(RichText::new("¡Completo!").color(theme::OK)),
            );
        }
    }
    ui.add_enabled_ui(done > 0, |ui| {
        if ui.add_sized([wide, 40.0], theme::primary("Guardar paquete")).clicked() {
            save(app);
        }
        let clear = egui::Button::new(RichText::new("Empezar de cero").color(theme::TEXT_DIM)).frame(false);
        if ui.add_sized([wide, 24.0], clear).clicked() {
            app.create.slots.clear();
            app.create.role = Role::Normal;
        }
    });
}

fn column(ui: &mut egui::Ui, rect: Rect, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.painter().rect(
        rect,
        0.0,
        theme::CARD,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    let inner = egui::UiBuilder::new().id_salt(id).max_rect(rect.shrink(14.0));
    ui.scope_builder(inner, add);
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    title(
        ui,
        "Crear",
        "Una imagen o GIF por apariencia. Las que dejes vacías usan las de Windows",
    );
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let space = Vec2::new(ui.available_width(), ui.available_height().max(470.0));
        let (area, _) = ui.allocate_exact_size(space, Sense::hover());
        let gap = 12.0;
        let left = (area.width() * 0.31).clamp(215.0, 360.0);
        let right = (area.width() * 0.25).clamp(185.0, 290.0);
        let middle = area.width() - left - right - gap * 2.0;
        let at =
            |x: f32, width: f32| Rect::from_min_size(area.min + Vec2::new(x, 0.0), Vec2::new(width, area.height()));
        column(ui, at(0.0, left), "slots", |ui| slots(app, ui));
        column(ui, at(left + gap, middle), "editor", |ui| editor(app, ui));
        column(ui, at(left + middle + gap * 2.0, right), "options", |ui| {
            options(app, ui)
        });
    });
}

fn export_file(app: &mut App, role: Role) {
    let Some(slot) = app.create.slots.get(&role) else {
        return;
    };
    let (source, hot, size) = (slot.source.clone(), slot.hot, app.create.size);
    let ext = if source.len() > 1 { "ani" } else { "cur" };
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Cursor", &[ext])
        .set_file_name(format!("cursor.{ext}"))
        .save_file()
    else {
        return;
    };
    app.spawn(
        move || {
            let (_, data) = convert::export(&source, size, hot).map_err(|e| e.to_string())?;
            cursor_core::paths::atomic_write(&path, &data).map_err(|e| e.to_string())
        },
        |app, result| match result {
            Ok(()) => app.info("Cursor exportado"),
            Err(e) => app.error(e),
        },
    );
}

fn save(app: &mut App) {
    let name = app.create.name.trim().to_string();
    if name.is_empty() {
        app.error("Escribe un nombre de paquete");
        return;
    }
    let size = app.create.size;
    let work: Vec<_> = app
        .create
        .slots
        .iter()
        .map(|(r, s)| (*r, s.source.clone(), s.hot))
        .collect();
    app.spawn(
        move || {
            let mut id = None;
            for (role, source, hot) in work {
                let (_, data) = convert::export(&source, size, hot).map_err(|e| e.to_string())?;
                id = Some(packs::upsert_role(&name, role, &data).map_err(|e| e.to_string())?);
            }
            id.ok_or_else(|| "no hay imágenes".to_string())
        },
        |app, result| match result {
            Ok(id) => {
                app.refresh();
                app.select_only(id);
                app.view = View::All;
                app.page = Page::Library;
                app.info("Paquete guardado en la biblioteca");
            }
            Err(e) => app.error(e),
        },
    );
}
