use crate::dialogs::{self, Dialog};
use crate::pages::{self, create::CreateState, explore::ExploreState};
use crate::widgets::{self, Icon};
use crate::{daemon, preview, theme};
use cursor_core::config::Config;
use cursor_core::importer::{self, Report};
use cursor_core::ipc::Request;
use cursor_core::packs::{self, Pack};
use eframe::egui::{self, RichText};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

pub const TITLE: &str = "RustCursor";

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Library,
    Explore,
    Import,
    Create,
    Settings,
}

#[derive(Clone, PartialEq)]
pub enum View {
    All,
    Favorites,
    Folder(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortBy {
    Name,
    Recent,
    Favorite,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ListStyle {
    Small,
    Medium,
    Large,
    Details,
}

pub struct Dragged(pub Vec<String>);

type Job = Box<dyn FnOnce(&mut App) + Send>;

pub struct App {
    pub page: Page,
    pub config: Config,
    pub packs: Vec<Pack>,
    pub previews: preview::Cache,
    pub search: String,

    pub selection: BTreeSet<String>,

    pub anchor: Option<String>,
    pub view: View,
    pub sort: SortBy,
    pub dialog: Option<Dialog>,

    pub added: HashMap<String, std::time::SystemTime>,
    pub list_style: ListStyle,

    pub expanded: Option<String>,
    pub profile_name: String,
    pub size: u32,
    pub import_url: String,
    pub new_catalog: String,
    pub explore: ExploreState,
    pub create: CreateState,
    logo: egui::TextureHandle,
    pub busy: usize,

    message: Option<(String, bool, f64)>,
    ctx: egui::Context,
    tx: Sender<Job>,
    rx: Receiver<Job>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let (tx, rx) = std::sync::mpsc::channel();
        let config = Config::load();
        let mut app = Self {
            page: Page::Library,
            selection: config.active_pack.iter().cloned().collect(),
            anchor: None,
            view: View::All,
            sort: SortBy::Name,
            dialog: None,
            added: HashMap::new(),
            list_style: ListStyle::Medium,
            expanded: None,
            size: config.size,
            config,
            packs: Vec::new(),
            previews: preview::Cache::default(),
            search: String::new(),
            profile_name: String::new(),
            import_url: String::new(),
            new_catalog: String::new(),
            explore: ExploreState::default(),
            create: CreateState::default(),
            logo: cc.egui_ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied(
                    [64, 64],
                    include_bytes!("../../../assets/rustcursor-64.rgba"),
                ),
                egui::TextureOptions::LINEAR,
            ),
            busy: 0,
            message: None,
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
        };
        app.refresh();
        app.daemon(Request::GetStatus, "");
        app
    }

    pub fn refresh(&mut self) {
        match packs::list() {
            Ok(list) => self.packs = list,
            Err(e) => self.error(e.to_string()),
        }
        self.added = self
            .packs
            .iter()
            .filter_map(|p| Some((p.id.clone(), std::fs::metadata(&p.dir).and_then(|m| m.created()).ok()?)))
            .collect();
        let packs = &self.packs;
        self.selection.retain(|id| packs.iter().any(|p| &p.id == id));
        self.config = Config::load();
        self.previews.clear();
    }

    pub fn select_only(&mut self, id: String) {
        self.anchor = Some(id.clone());
        self.selection = BTreeSet::from([id]);
    }

    pub fn folders(&self) -> Vec<String> {
        let mut all: BTreeSet<String> = self.config.folders.iter().cloned().collect();
        all.extend(self.packs.iter().filter_map(|p| p.manifest.folder.clone()));
        all.into_iter().collect()
    }

    pub fn context(&self) -> &egui::Context {
        &self.ctx
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), false, self.ctx.input(|i| i.time)));
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), true, self.ctx.input(|i| i.time)));
    }

    pub fn spawn<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut App, Result<T, String>) + Send + 'static,
    ) {
        self.busy += 1;
        self.spawn_quiet(work, |app, result| {
            app.busy = app.busy.saturating_sub(1);
            done(app, result);
        });
    }

    pub fn spawn_quiet<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut App, Result<T, String>) + Send + 'static,
    ) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .unwrap_or_else(|_| Err("error interno en la tarea".into()));

            let _ = tx.send(Box::new(move |app: &mut App| done(app, result)));
            ctx.request_repaint();
        });
    }

    pub fn daemon(&mut self, request: Request, success: &'static str) {
        self.spawn(
            move || daemon::request(&request),
            move |app, result| match result {
                Ok(_) => {
                    app.config = Config::load();
                    if !success.is_empty() {
                        app.info(success);
                    }
                }
                Err(e) => app.error(e),
            },
        );
    }

    pub fn apply_pack(&mut self, id: String, size: u32) {
        self.daemon(Request::ApplyPack { pack: id, size }, "Cursores aplicados");
    }

    pub fn restore(&mut self) {
        self.spawn(daemon::restore, |app, result| match result {
            Ok(_) => {
                app.config = Config::load();
                app.info("Cursor de Windows restaurado");
            }
            Err(e) => app.error(e),
        });
    }

    pub fn save_config(&mut self, change: impl FnOnce(&mut Config)) {
        match Config::update(change) {
            Ok(c) => self.config = c,
            Err(e) => self.error(e.to_string()),
        }
    }

    pub fn update_config(&mut self, change: impl FnOnce(&mut Config)) {
        match Config::update(change) {
            Ok(c) => {
                self.config = c;
                self.daemon(Request::Reload, "");
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    pub fn report(&mut self, result: Result<Report, String>) {
        match result {
            Ok(r) => {
                self.refresh();
                self.view = View::All;
                if let Some(id) = r.installed.first() {
                    self.select_only(id.clone());
                }
                self.page = Page::Library;
                let extra = if r.warnings.is_empty() {
                    String::new()
                } else {
                    format!(" · {} avisos: {}", r.warnings.len(), r.warnings.join("; "))
                };
                self.info(format!(
                    "Instalado: {}{extra}",
                    pages::library::packs_text(r.installed.len())
                ));
            }
            Err(e) => self.error(e),
        }
    }

    pub fn import_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.info("Importando…");
        self.spawn(
            move || importer::import(&paths, "local").map_err(|e| e.to_string()),
            App::report,
        );
    }

    fn handle_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if dropped.is_empty() {
            return;
        }
        let (images, others): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("gif"))
        });
        if let Some(image) = images.into_iter().next() {
            self.page = Page::Create;
            pages::create::open(self, image);
        }
        self.import_paths(others);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(34.0), egui::Sense::hover());
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
            ui.painter().image(self.logo.id(), rect, uv, egui::Color32::WHITE);
            ui.label(RichText::new("RustCursor").font(theme::bold(19.0)));
        });
        ui.add_space(14.0);
        let items = [
            (Page::Library, Icon::Library, "Biblioteca"),
            (Page::Explore, Icon::Explore, "Explorar"),
            (Page::Import, Icon::Import, "Importar"),
            (Page::Create, Icon::Create, "Crear"),
            (Page::Settings, Icon::Settings, "Ajustes"),
        ];
        for (page, icon, label) in items {
            let active = self.page == page && (page != Page::Library || self.view == View::All);
            let count = (page == Page::Library).then_some(self.packs.len());
            if widgets::nav(ui, icon, label, active, count).clicked() {
                self.page = page;
                if page == Page::Library {
                    self.open_view(View::All);
                }
            }
        }
        egui::TopBottomPanel::bottom("current")
            .frame(egui::Frame::new())
            .show_separator_line(false)
            .show_inside(ui, |ui| self.current(ui));
        ui.add_space(16.0);
        ui.label(RichText::new("CARPETAS").font(theme::bold(11.0)).color(theme::TEXT_DIM));
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| self.folder_list(ui));
    }

    fn open_view(&mut self, view: View) {
        self.page = Page::Library;
        if self.view != view {
            self.view = view;
            self.selection.clear();
        }
    }

    fn folder_list(&mut self, ui: &mut egui::Ui) {
        let in_library = self.page == Page::Library;
        let favorites = self.packs.iter().filter(|p| p.manifest.favorite).count();
        let active = in_library && self.view == View::Favorites;
        let row = widgets::nav(ui, Icon::Star, "Favoritos", active, Some(favorites));
        if row.clicked() {
            self.open_view(View::Favorites);
        }
        if let Some(drag) = drop_on(ui, &row) {
            dialogs::set_favorite(self, &drag.0, true);
        }
        for name in self.folders() {
            let count = self
                .packs
                .iter()
                .filter(|p| p.manifest.folder.as_ref() == Some(&name))
                .count();
            let view = View::Folder(name.clone());
            let row = widgets::nav(ui, Icon::Folder, &name, in_library && self.view == view, Some(count));
            if row.clicked() {
                self.open_view(view);
            }
            if let Some(drag) = drop_on(ui, &row) {
                dialogs::move_to(self, &drag.0, Some(&name));
            }
            row.context_menu(|ui| {
                if ui.button("Renombrar").clicked() {
                    self.dialog = Some(Dialog::RenameFolder {
                        old: name.clone(),
                        name: name.clone(),
                    });
                    ui.close();
                }
                if ui.button("Eliminar carpeta").clicked() {
                    self.dialog = Some(Dialog::DeleteFolder(name.clone()));
                    ui.close();
                }
            });
        }
        let row = widgets::nav(ui, Icon::Plus, "Nueva carpeta", false, None);
        let dropped = drop_on(ui, &row);
        if row.clicked() || dropped.is_some() {
            let ids = dropped.map(|d| d.0.clone()).unwrap_or_default();
            self.dialog = Some(Dialog::NewFolder {
                name: String::new(),
                ids,
            });
        }
    }

    fn current(&mut self, ui: &mut egui::Ui) {
        let active = self
            .config
            .active_pack
            .as_ref()
            .and_then(|id| self.packs.iter().find(|p| &p.id == id));
        let name = active.map_or_else(|| "Windows".to_string(), |p| p.manifest.name.clone());
        theme::card().inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.small(RichText::new("EN USO").color(theme::OK));
            ui.add(egui::Label::new(RichText::new(name).font(theme::bold(14.0))).truncate());
        });
        let button = egui::Button::new(RichText::new("Restaurar Windows").color(theme::DANGER))
            .fill(theme::DANGER.gamma_multiply(0.1));
        if ui.add_sized([ui.available_width(), 34.0], button).clicked() {
            self.restore();
        }
    }

    fn toast(&mut self, ctx: &egui::Context) {
        let Some((text, error, since)) = &self.message else {
            return;
        };
        let life = if *error { 9.0 } else { 3.5 };
        let left = life - (ctx.input(|i| i.time) - since);
        if left <= 0.0 && self.busy == 0 {
            self.message = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.2)));
        let color = if *error { theme::DANGER } else { theme::OK };
        let mut close = false;
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, [-18.0, 18.0])
            .show(ctx, |ui| {
                let frame = theme::card().inner_margin(12).stroke(egui::Stroke::new(1.0_f32, color));
                let response = frame.show(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.horizontal(|ui| {
                        if self.busy > 0 {
                            ui.spinner();
                        }
                        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                    });
                });
                close = response.response.interact(egui::Sense::click()).clicked();
            });
        if close {
            self.message = None;
        }
    }
}

fn drop_on(ui: &egui::Ui, row: &egui::Response) -> Option<std::sync::Arc<Dragged>> {
    if row.dnd_hover_payload::<Dragged>().is_some() {
        let stroke = egui::Stroke::new(1.5_f32, theme::ACCENT);
        ui.painter()
            .rect_stroke(row.rect, 0.0, stroke, egui::StrokeKind::Inside);
    }
    row.dnd_release_payload::<Dragged>()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(job) = self.rx.try_recv() {
            job(self);
        }
        self.handle_drop(ctx);

        egui::SidePanel::left("sidebar")
            .exact_width(220.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::SIDEBAR).inner_margin(14))
            .show(ctx, |ui| self.sidebar(ui));

        let frame = egui::Frame::new().fill(theme::BG).inner_margin(22);
        egui::CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| match self.page {
                Page::Library => pages::library::show(self, ui),
                Page::Explore => pages::explore::show(self, ui),
                Page::Import => pages::import::show(self, ui),
                Page::Create => pages::create::show(self, ui),
                Page::Settings => pages::settings::show(self, ui),
            });

        dialogs::show(self, ctx);
        self.toast(ctx);

        if let (Some(drag), Some(pos)) = (egui::DragAndDrop::payload::<Dragged>(ctx), ctx.pointer_latest_pos()) {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("drag")));
            let text = format!("Mover {}", pages::library::packs_text(drag.0.len()));
            let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            let rect = egui::Rect::from_min_size(pos + egui::vec2(14.0, 10.0), galley.size() + egui::vec2(20.0, 12.0));
            painter.rect_filled(rect, 0.0, theme::ACCENT);
            painter.galley(rect.min + egui::vec2(10.0, 6.0), galley, egui::Color32::WHITE);
        }

        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop")));
            let rect = ctx.content_rect();
            painter.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(215));
            let stroke = egui::Stroke::new(2.0_f32, theme::ACCENT);
            painter.rect_stroke(rect.shrink(24.0), 0.0, stroke, egui::StrokeKind::Inside);
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Suelta para importar",
                theme::bold(28.0),
                theme::TEXT,
            );
        }
    }
}
