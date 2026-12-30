#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod interact;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() {
    if let Err(e) = app::run() {
        app::log(&format!("error fatal: {e:#}"));
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("cursor-daemon solo funciona en Windows");
}
