#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod daemon;
#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod pages;
#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod widgets;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use cursor_core::win::{focus_window, NamedMutex};
    let Some(_instance) = NamedMutex::try_lock("Local\\RustCursorUi")? else {
        focus_window(app::TITLE);
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(app::TITLE)
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 580.0])
            .with_drag_and_drop(true)
            .with_icon(eframe::egui::IconData {
                rgba: include_bytes!("../../../assets/rustcursor-64.rgba").to_vec(),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };

    eframe::run_native(app::TITLE, options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
        .map_err(|e| anyhow::anyhow!("no se pudo iniciar la interfaz: {e}"))
}

#[cfg(not(windows))]
fn main() {
    eprintln!("cursor-ui solo funciona en Windows");
}
