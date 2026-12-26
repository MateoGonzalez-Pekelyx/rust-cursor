use crate::app::App;
use crate::preview::Anim;
use crate::theme;
use cursor_core::sources::{self, Download, Gallery, GalleryItem, Sort};
use eframe::egui::{self, RichText, Sense, Vec2};
use std::collections::HashMap;

const CARD_W: f32 = 236.0;
const IMAGE_H: f32 = 140.0;
const MAX_LOADING: usize = 4;

const TAGS: [(&str, &str); 7] = [
    ("Todos", ""),
    ("Animados", "animated"),
    ("Anime", "anime"),
    ("Neón", "neon"),
    ("Pixel", "pixel"),
    ("macOS", "mac"),
    ("Oscuros", "dark"),
];

enum Thumb {
    Loading,
    Ready(Anim),
    Failed,
}

#[derive(Default)]
pub struct State {
    query: String,
    sort: Sort,
    page: u32,
    items: Vec<GalleryItem>,
    total: u64,
    thumbs: HashMap<String, Thumb>,
    loading: usize,

    request: u64,
    started: bool,
    fetching: bool,
    failed: Option<String>,

    choose: Option<(GalleryItem, Vec<Download>)>,
}

fn load(app: &mut App) {
    let state = &mut app.explore.gallery;
    state.started = true;
    state.fetching = true;
    state.failed = None;
    state.request += 1;
    let (query, sort, page, request) = (state.query.clone(), state.sort, state.page, state.request);
    app.spawn(
        move || Gallery::fetch(&query, sort, page).map_err(|e| e.to_string()),
        move |app, result| {
            let state = &mut app.explore.gallery;
            if state.request != request {
                return;
            }
            state.fetching = false;
            state.thumbs.clear();
            match result {
                Ok(g) => {
                    state.items = g.items;
                    state.total = g.total;
                }
                Err(e) => {
                    state.items.clear();
                    state.failed = Some(e.clone());
                    app.error(e);
                }
            }
        },
    );
}

fn request_thumb(app: &mut App, url: String) {
    let state = &mut app.explore.gallery;
    if state.loading >= MAX_LOADING || state.thumbs.contains_key(&url) {
        return;
    }
    state.loading += 1;
    state.thumbs.insert(url.clone(), Thumb::Loading);
    let request = state.request;
    let source = url.clone();
    app.spawn_quiet(
        move || sources::fetch_image(&source).map_err(|e| e.to_string()),
        move |app, result| {
            let ctx = app.context().clone();
            let state = &mut app.explore.gallery;
            state.loading = state.loading.saturating_sub(1);
            if state.request != request {
                return;
            }
            let thumb = match result {
                Ok(frames) => Thumb::Ready(Anim::from_frames(&ctx, &url, &frames, egui::TextureOptions::LINEAR)),
                Err(_) => Thumb::Failed,
            };
            state.thumbs.insert(url, thumb);
        },
    );
}

fn install(app: &mut App, item: &GalleryItem, download: Download) {
    app.info(format!("Descargando {}…", download.label));
    let from = format!("Pling · {}", item.author);
    app.spawn(
        move || sources::install(&download, &from).map_err(|e| e.to_string()),
        App::report,
    );
}

fn pick(app: &mut App, item: GalleryItem) {
    app.info(format!("Consultando {}…", item.name));
    let id = item.id.clone();
    app.spawn(
        move || Gallery::downloads(&id).map_err(|e| e.to_string()),
        move |app, result| match result {
            Ok(mut files) => match files.len() {
                1 => {
                    if let Some(file) = files.pop() {
                        install(app, &item, file);
                    }
                }
                _ => app.explore.gallery.choose = Some((item, files)),
            },
            Err(e) => app.error(e),
        },
    );
}

fn count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1} k", n as f64 / 1_000.0),
        _ => format!("{:.1} M", n as f64 / 1_000_000.0),
    }
}

fn card(ui: &mut egui::Ui, item: &GalleryItem, thumb: Option<&Thumb>, enabled: bool) -> bool {
    let mut clicked = false;
    theme::card().inner_margin(8).show(ui, |ui| {
        let column = Vec2::new(CARD_W - 18.0, IMAGE_H + 116.0);
        ui.allocate_ui_with_layout(column, egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.set_width(column.x);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(CARD_W - 18.0, IMAGE_H), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, theme::BG);
            let note = match thumb {
                Some(Thumb::Ready(anim)) => {
                    let size = anim.size();
                    if size.x > 0.0 && size.y > 0.0 {
                        let scale = (rect.width() / size.x).min(rect.height() / size.y);
                        anim.paint(ui, egui::Rect::from_center_size(rect.center(), size * scale));
                    }
                    None
                }
                Some(Thumb::Failed) => Some("Sin vista previa"),
                _ if item.preview.is_none() => Some("Sin vista previa"),
                _ => Some("Cargando…"),
            };
            if let Some(note) = note {
                let font = egui::FontId::proportional(13.0);
                ui.painter()
                    .text(rect.center(), egui::Align2::CENTER_CENTER, note, font, theme::TEXT_DIM);
            }
            ui.add(egui::Label::new(RichText::new(&item.name).strong()).truncate())
                .on_hover_text(&item.name);
            let info = format!("{} · {} descargas", item.author, count(item.downloads));
            ui.add(egui::Label::new(RichText::new(info).size(11.0).color(theme::TEXT_DIM)).truncate());
            let button = theme::primary("Instalar").min_size(Vec2::new(CARD_W - 18.0, 32.0));
            clicked = ui.add_enabled(enabled, button).clicked();
            if item.page.starts_with("https://") {
                ui.hyperlink_to(RichText::new("Ver ficha").size(12.0), &item.page);
            }
        });
    });
    clicked
}

fn chooser(app: &mut App, ctx: &egui::Context) {
    let Some((item, files)) = &app.explore.gallery.choose else {
        return;
    };
    let mut open = true;
    let mut chosen = None;
    egui::Window::new(format!("Variantes de {}", item.name))
        .id(egui::Id::new("variants"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for file in files {
                    if ui
                        .add(egui::Button::new(&file.label).min_size(Vec2::new(360.0, 28.0)))
                        .clicked()
                    {
                        chosen = Some((item.clone(), file.clone()));
                    }
                }
            });
        });
    if let Some((item, file)) = chosen {
        app.explore.gallery.choose = None;
        install(app, &item, file);
    } else if !open {
        app.explore.gallery.choose = None;
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let mut reload = !app.explore.gallery.started;
    let mut search = false;
    ui.horizontal(|ui| {
        let state = &mut app.explore.gallery;
        let edit = ui.add(egui::TextEdit::singleline(&mut state.query).hint_text("Buscar diseños (en inglés)…"));
        search |= edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        search |= ui.add(theme::primary("Buscar")).clicked();
        let current = Sort::ALL.iter().find(|s| s.0 == state.sort).map_or("", |s| s.1);
        egui::ComboBox::from_id_salt("sort")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (sort, label) in Sort::ALL {
                    search |= ui.selectable_value(&mut state.sort, sort, label).changed();
                }
            });
    });
    ui.horizontal_wrapped(|ui| {
        let state = &mut app.explore.gallery;
        for (label, query) in TAGS {
            if ui.selectable_label(state.query == query, label).clicked() {
                state.query = query.into();
                search = true;
            }
        }
    });
    if search {
        app.explore.gallery.page = 0;
        reload = true;
    }

    let state = &app.explore.gallery;
    let pages = state.total.div_ceil(u64::from(sources::PAGE_SIZE)).max(1);
    let mut turn = None;
    ui.horizontal(|ui| {
        let idle = !state.fetching;
        if ui
            .add_enabled(idle && state.page > 0, egui::Button::new("‹ Anterior"))
            .clicked()
        {
            turn = Some(state.page - 1);
        }
        let more = u64::from(state.page) + 1 < pages;
        if ui.add_enabled(idle && more, egui::Button::new("Siguiente ›")).clicked() {
            turn = Some(state.page + 1);
        }
        let text = format!("Página {} de {pages} · {} temas", state.page + 1, state.total);
        ui.label(RichText::new(text).color(theme::TEXT_DIM));
    });
    if let Some(page) = turn {
        app.explore.gallery.page = page;
        reload = true;
    }
    if reload {
        load(app);
    }

    let enabled = app.busy == 0;
    let mut wanted = Vec::new();
    let mut picked = None;
    let state = &app.explore.gallery;
    egui::ScrollArea::vertical()
        .id_salt((state.page, state.request))
        .auto_shrink(false)
        .show(ui, |ui| {
            if state.items.is_empty() {
                let text = match &state.failed {
                    _ if state.fetching => "Cargando diseños…".to_string(),
                    Some(e) => format!("No se pudo cargar la galería: {e}"),
                    None => "No hay resultados. Prueba con otra palabra.".to_string(),
                };
                ui.label(RichText::new(text).color(theme::TEXT_DIM));
                if state.failed.is_some() && ui.button("Reintentar").clicked() {
                    turn = Some(state.page);
                }
                return;
            }
            let columns = ((ui.available_width() / (CARD_W + 10.0)) as usize).max(1);

            let used = columns as f32 * (CARD_W + 10.0) - 10.0;
            let margin = ((ui.available_width() - used) / 2.0).max(0.0);
            for row in state.items.chunks(columns) {
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    for item in row {
                        let thumb = item.preview.as_ref().and_then(|u| state.thumbs.get(u));
                        if thumb.is_none() {
                            let near = ui.clip_rect().expand(IMAGE_H * 2.0);
                            if ui.cursor().top() < near.bottom() {
                                wanted.extend(item.preview.clone());
                            }
                        }
                        if card(ui, item, thumb, enabled) {
                            picked = Some(item.clone());
                        }
                    }
                });
            }
        });

    if !reload && turn.is_some() && app.explore.gallery.failed.is_some() {
        load(app);
    }
    for url in wanted {
        request_thumb(app, url);
    }
    if let Some(item) = picked {
        pick(app, item);
    }
    chooser(app, ui.ctx());
}
