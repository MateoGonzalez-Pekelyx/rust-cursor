use super::title;
use crate::app::{App, Page, View};
use crate::preview::Anim;
use crate::theme;
use crate::widgets::{self, Icon};
use cursor_core::convert::{self, SourceFrame};
use cursor_core::effects::{Effect, Form, Kind, Sim, Trigger, MAX_EFFECTS};
use cursor_core::format::Frame;
use cursor_core::interaction::{Interaction, State};
use cursor_core::ipc::Request;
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

/// `None` es la imagen en reposo.
type Stage = Option<State>;

const STAGES: [(Stage, &str); 4] = [
    (None, "Normal"),
    (Some(State::Pressed), "Al apretar"),
    (Some(State::Dragging), "Arrastrando"),
    (Some(State::Released), "Al soltar"),
];

#[derive(Default)]
struct Try {
    origin: Option<egui::Pos2>,
    dragging: bool,
    released_at: Option<f64>,
}

pub struct CreateState {
    effects_tab: bool,
    effects: Vec<Effect>,
    /// Si no se tocaron, al guardar se respetan los que ya tenga el paquete.
    effects_touched: bool,
    preview: Sim,
    preview_down: bool,
    slots: BTreeMap<(Role, Stage), Slot>,
    stage: Stage,
    interaction: Interaction,
    trying: Try,
    role: Role,
    size: u32,
    name: String,
}

impl Default for CreateState {
    fn default() -> Self {
        Self {
            effects_tab: false,
            effects: Vec::new(),
            effects_touched: false,
            preview: Sim::default(),
            preview_down: false,
            slots: BTreeMap::new(),
            stage: None,
            interaction: Interaction::default(),
            trying: Try::default(),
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
    let (role, stage) = (app.create.role, app.create.stage);
    app.spawn(
        move || convert::load(&path).map_err(|e| e.to_string()),
        move |app, result| match result {
            Ok(frames) => {
                // Los estados heredan el punto de clic de la imagen normal para que no salte.
                let hot = match app.create.slots.get(&(role, None)) {
                    Some(base) if stage.is_some() => base.hot,
                    _ => default_hotspot(role, app.create.size),
                };
                let slot = Slot {
                    source: Arc::new(frames),
                    hot,
                    anim: None,
                };
                app.create.slots.insert((role, stage), slot);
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
        .find(|r| !state.slots.contains_key(&(*r, None)))
}

fn ensure_anim<'a>(slot: &'a mut Slot, ctx: &egui::Context, key: (Role, Stage), size: u32) -> &'a Anim {
    let Slot { source, hot, anim } = slot;
    anim.get_or_insert_with(|| {
        let frames: Vec<Frame> = source
            .iter()
            .map(|f| Frame {
                bitmap: convert::render(&f.image, size, *hot),
                delay_ms: f.delay_ms,
            })
            .collect();
        Anim::from_frames(ctx, &format!("slot-{key:?}"), &frames, TextureOptions::LINEAR)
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
                let extras = State::ALL
                    .into_iter()
                    .filter(|s| app.create.slots.contains_key(&(role, Some(*s))))
                    .count();
                for i in 0..extras {
                    let at = rect.left_top() + Vec2::new(8.0 + i as f32 * 8.0, 8.0);
                    ui.painter()
                        .rect_filled(Rect::from_center_size(at, Vec2::splat(5.0)), 0.0, theme::ACCENT);
                }
                match app.create.slots.get_mut(&(role, None)) {
                    Some(slot) => {
                        let side = (tile.y - 32.0).min(48.0);
                        let at = Rect::from_center_size(center, Vec2::splat(side));
                        ensure_anim(slot, ui.ctx(), (role, None), size).paint(ui, at);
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
    ui.horizontal(|ui| {
        let each = (ui.available_width() - ui.spacing().item_spacing.x * 3.0) / 4.0;
        for (stage, label) in STAGES {
            let filled = app.create.slots.contains_key(&(role, stage));
            let text = RichText::new(label).size(12.0);
            let text = if filled { text.color(theme::OK) } else { text };
            let button = egui::Button::selectable(app.create.stage == stage, text);
            if ui.add_sized([each, 26.0], button).clicked() {
                app.create.stage = stage;
            }
        }
    });
    let key = (role, app.create.stage);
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
    let Some(slot) = app.create.slots.get_mut(&key) else {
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
    ensure_anim(slot, ui.ctx(), key, size).paint(ui, rect);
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
            app.create.slots.remove(&key);
        }
        if ui.button("Exportar…").clicked() {
            export_file(app, key);
        }
    });
}

fn options(app: &mut App, ui: &mut egui::Ui) {
    let wide = ui.available_width();
    ui.label(RichText::new("Nombre del paquete").color(theme::TEXT_DIM));
    ui.add(egui::TextEdit::singleline(&mut app.create.name).desired_width(f32::INFINITY));
    let name = app.create.name.trim();
    if let Some(existing) = app.packs.iter().find(|p| p.manifest.name == name) {
        ui.small(RichText::new("Ya existe: se actualizarán sus cursores").color(theme::STAR));
        if !existing.manifest.effects.is_empty() && ui.button("Cargar sus efectos").clicked() {
            app.create.effects = existing.manifest.effects.clone();
            app.create.interaction = existing.manifest.interaction;
            app.create.effects_touched = true;
            app.create.effects_tab = true;
        }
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

    ui.label(RichText::new("Clics").color(theme::TEXT_DIM));
    let settings = &mut app.create.interaction;
    ui.add(egui::Slider::new(&mut settings.release_ms, 50..=2000).suffix(" ms"))
        .on_hover_text("Cuánto dura la imagen «Al soltar»");
    ui.checkbox(&mut settings.right_click, "Reaccionar al clic derecho");
    ui.checkbox(&mut settings.middle_click, "Reaccionar a la rueda");

    ui.label(RichText::new("Pruébalo").color(theme::TEXT_DIM));
    let height = (ui.available_height() - 170.0).max(80.0);
    let (pad, response) = ui.allocate_exact_size(Vec2::new(wide, height), Sense::click_and_drag());
    ui.painter().rect_filled(pad, 0.0, theme::TILE);
    try_pad(app, ui, pad, &response);

    let done = app.create.slots.keys().filter(|k| k.1.is_none()).count();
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
                app.create.stage = None;
            }
        }
        None => {
            ui.add_sized(
                [wide, 32.0],
                egui::Label::new(RichText::new("¡Completo!").color(theme::OK)),
            );
        }
    }
    ui.add_enabled_ui(!app.create.slots.is_empty() || app.create.effects_touched, |ui| {
        if ui.add_sized([wide, 40.0], theme::primary("Guardar paquete")).clicked() {
            save(app);
        }
        let clear = egui::Button::new(RichText::new("Empezar de cero").color(theme::TEXT_DIM)).frame(false);
        if ui.add_sized([wide, 24.0], clear).clicked() {
            app.create.slots.clear();
            app.create.role = Role::Normal;
            app.create.stage = None;
            app.create.effects.clear();
            app.create.effects_touched = false;
            app.create.interaction = Interaction::default();
        }
    });
}

fn try_pad(app: &mut App, ui: &egui::Ui, pad: Rect, response: &egui::Response) {
    let (role, size) = (app.create.role, app.create.size);
    let settings = app.create.interaction;
    let (now, pos, down) = ui.input(|i| {
        let down = i.pointer.primary_down()
            || (settings.right_click && i.pointer.secondary_down())
            || (settings.middle_click && i.pointer.middle_down());
        (i.time, i.pointer.latest_pos(), down)
    });
    let has_release = app.create.slots.contains_key(&(role, Some(State::Released)));
    let trying = &mut app.create.trying;
    let started = down && (response.hovered() || response.is_pointer_button_down_on());
    if let (true, Some(pos)) = (down && (trying.origin.is_some() || started), pos) {
        let origin = *trying.origin.get_or_insert(pos);
        trying.dragging |= origin.distance(pos) > 6.0;
        trying.released_at = None;
    } else if trying.origin.take().is_some() {
        trying.dragging = false;
        trying.released_at = has_release.then_some(now);
    }
    let held = trying.origin.is_some();
    let left = trying
        .released_at
        .map(|t| f64::from(settings.release_ms) / 1000.0 - (now - t))
        .filter(|left| *left > 0.0);
    let wanted = if held && trying.dragging {
        vec![Some(State::Dragging), Some(State::Pressed), None]
    } else if held {
        vec![Some(State::Pressed), None]
    } else if let Some(left) = left {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
        vec![Some(State::Released), None]
    } else {
        vec![None]
    };
    let stage = wanted.into_iter().find(|s| app.create.slots.contains_key(&(role, *s)));
    let note = match stage.and_then(|s| app.create.slots.get_mut(&(role, s)).map(|slot| (s, slot))) {
        Some((stage, slot)) if response.hovered() || held => {
            ensure_anim(slot, ui.ctx(), (role, stage), size).follow_pointer(ui.ctx(), size);
            None
        }
        Some(_) => Some("Pasa el ratón, haz clic y arrastra"),
        None => Some("Primero elige una imagen"),
    };
    if let Some(note) = note {
        let font = FontId::proportional(12.0);
        ui.painter()
            .text(pad.center(), Align2::CENTER_CENTER, note, font, theme::TEXT_DIM);
    }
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
        "Una imagen o GIF por apariencia y por clic. Lo que dejes vacío no cambia",
    );
    ui.horizontal(|ui| {
        for (tab, label) in [(false, "Imágenes"), (true, "Efectos")] {
            let button = egui::Button::selectable(app.create.effects_tab == tab, label);
            if ui.add_sized([130.0, 30.0], button).clicked() {
                app.create.effects_tab = tab;
            }
        }
    });
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let space = Vec2::new(ui.available_width(), ui.available_height().max(600.0));
        let (area, _) = ui.allocate_exact_size(space, Sense::hover());
        let gap = 12.0;
        let left = (area.width() * 0.31).clamp(215.0, 360.0);
        let right = (area.width() * 0.25).clamp(185.0, 290.0);
        let middle = area.width() - left - right - gap * 2.0;
        let at =
            |x: f32, width: f32| Rect::from_min_size(area.min + Vec2::new(x, 0.0), Vec2::new(width, area.height()));
        if app.create.effects_tab {
            column(ui, at(0.0, left), "effects", |ui| effect_list(app, ui));
            column(ui, at(left + gap, middle), "stage", |ui| effect_stage(app, ui));
        } else {
            column(ui, at(0.0, left), "slots", |ui| slots(app, ui));
            column(ui, at(left + gap, middle), "editor", |ui| editor(app, ui));
        }
        column(ui, at(left + middle + gap * 2.0, right), "options", |ui| {
            options(app, ui)
        });
    });
}

fn effect_list(app: &mut App, ui: &mut egui::Ui) {
    ui.label(RichText::new("Efectos").font(theme::bold(18.0)));
    let state = &mut app.create;
    ui.add_enabled_ui(state.effects.len() < MAX_EFFECTS, |ui| {
        ui.horizontal_wrapped(|ui| {
            for kind in Kind::ALL {
                if ui.button(format!("+ {}", kind.label())).clicked() {
                    state.effects.push(Effect::new(kind));
                    state.effects_touched = true;
                }
            }
        });
    });
    let before = state.effects.clone();
    let mut remove = None;
    egui::ScrollArea::vertical()
        .id_salt("effect-list")
        .auto_shrink(false)
        .show(ui, |ui| {
            for (i, e) in state.effects.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    theme::card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(e.kind.label()).strong());
                            ui.color_edit_button_srgb(&mut e.color);
                            if ui.button("Quitar").clicked() {
                                remove = Some(i);
                            }
                        });
                        if e.kind.uses_trigger() {
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut e.trigger, Trigger::Press, "Al apretar");
                                ui.selectable_value(&mut e.trigger, Trigger::Release, "Al soltar");
                            });
                        }
                        ui.add(egui::Slider::new(&mut e.size, 2..=150).text("Tamaño"));
                        if e.kind != Kind::Glow {
                            ui.add(egui::Slider::new(&mut e.duration_ms, 80..=3000).text("ms"));
                        }
                        ui.add(egui::Slider::new(&mut e.intensity, 1..=10).text("Fuerza"));
                    });
                });
            }
        });
    if let Some(i) = remove {
        state.effects.remove(i);
    }
    if state.effects != before {
        state.effects_touched = true;
        state.preview = Sim::default();
    }
}

fn effect_stage(app: &mut App, ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| ui.label(RichText::new("Mueve y haz clic aquí").color(theme::TEXT_DIM)));
    let (pad, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    ui.painter().rect_filled(pad, 0.0, theme::BG);
    let state = &mut app.create;
    if state.preview.is_empty() && !state.effects.is_empty() {
        state.preview = Sim::new(&state.effects);
    }
    let settings = state.interaction;
    let (time, pos, down) = ui.input(|i| {
        let down = i.pointer.primary_down()
            || (settings.right_click && i.pointer.secondary_down())
            || (settings.middle_click && i.pointer.middle_down());
        (i.time, i.pointer.latest_pos(), down)
    });
    let now = (time * 1000.0) as u64;
    let inside = pos.filter(|p| pad.contains(*p));
    state.preview.pointer(inside.map(|p| (p.x, p.y)), now);
    let down = down && (response.hovered() || response.is_pointer_button_down_on());
    if let Some(p) = inside {
        if down && !state.preview_down {
            state.preview.click(Trigger::Press, p.x, p.y, now);
        } else if !down && state.preview_down {
            state.preview.click(Trigger::Release, p.x, p.y, now);
        }
    }
    state.preview_down = down;

    let painter = ui.painter().with_clip_rect(pad);
    for s in state.preview.shapes(now) {
        let [r, g, b] = s.color;
        let color = |a: f32| egui::Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0) as u8);
        let center = egui::pos2(s.x, s.y);
        match &s.form {
            Form::Dot => {
                painter.circle_filled(center, s.r, color(s.alpha));
            }
            Form::Ring(w) => {
                painter.circle_stroke(center, s.r, Stroke::new(*w as f32, color(s.alpha)));
            }
            Form::Stroke(nodes) => {
                for pair in nodes.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    painter.line_segment(
                        [egui::pos2(a.x, a.y), egui::pos2(b.x, b.y)],
                        Stroke::new(a.r + b.r, color((a.alpha + b.alpha) / 2.0)),
                    );
                }
            }
            Form::Soft => {
                for step in 1..=8 {
                    painter.circle_filled(center, s.r * step as f32 / 8.0, color(s.alpha / 8.0));
                }
            }
        }
    }
    if state.preview.animating() {
        ui.ctx().request_repaint();
    }
}

fn export_file(app: &mut App, key: (Role, Stage)) {
    let Some(slot) = app.create.slots.get(&key) else {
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
    let interaction = app.create.interaction;
    let effects = app.create.effects_touched.then(|| app.create.effects.clone());
    // Primero las imágenes normales: son las que crean el paquete.
    let mut work: Vec<_> = app
        .create
        .slots
        .iter()
        .map(|((r, stage), s)| (*r, *stage, s.source.clone(), s.hot))
        .collect();
    work.sort_by_key(|w| w.1);
    let existing = app.packs.iter().find(|p| p.manifest.name == name).map(|p| p.id.clone());
    if existing.is_none() && work.iter().all(|w| w.1.is_some()) {
        app.error("Agrega al menos una imagen en «Normal»");
        return;
    }
    app.spawn(
        move || {
            let mut id = existing;
            let mut has_states = false;
            for (role, stage, source, hot) in work {
                let (_, data) = convert::export(&source, size, hot).map_err(|e| e.to_string())?;
                match (stage, &id) {
                    (None, _) => id = Some(packs::upsert_role(&name, role, &data).map_err(|e| e.to_string())?),
                    (Some(state), Some(id)) => {
                        packs::set_state(id, role, state, &data).map_err(|e| e.to_string())?;
                        has_states = true;
                    }
                    (Some(_), None) => return Err("falta la imagen normal".to_string()),
                }
            }
            let id = id.ok_or_else(|| "no hay imágenes".to_string())?;
            if has_states || effects.is_some() {
                packs::edit(&id, |m| {
                    m.interaction = interaction;
                    if let Some(effects) = effects {
                        m.effects = effects;
                    }
                })
                .map_err(|e| e.to_string())?;
            }
            Ok(id)
        },
        |app, result| match result {
            Ok(id) => {
                app.refresh();
                if app.config.active_pack.as_deref() == Some(id.as_str()) {
                    app.daemon(Request::Reload, "");
                }
                app.select_only(id);
                app.view = View::All;
                app.page = Page::Library;
                app.info("Paquete guardado en la biblioteca");
            }
            Err(e) => app.error(e),
        },
    );
}
