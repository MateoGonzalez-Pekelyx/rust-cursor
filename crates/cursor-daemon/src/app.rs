use crate::interact::{self, Live};
use crate::tray;
use anyhow::{Context, Result};
use cursor_core::config::Config;
use cursor_core::ipc::{self, Request, Response};
use cursor_core::packs::Pack;
use cursor_core::win::{autostart, cursors, NamedMutex};
use cursor_core::{paths, CoreError};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

static WINDOW: AtomicIsize = AtomicIsize::new(0);

static APPLY: Mutex<Option<Live>> = Mutex::new(None);

pub fn apply_lock() -> MutexGuard<'static, Option<Live>> {
    APPLY.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn log(message: &str) {
    use std::io::Write;
    let Ok(root) = paths::root() else { return };
    let _ = paths::ensure_dir(&root);
    let file = root.join("daemon.log");
    let truncate = std::fs::metadata(&file).is_ok_and(|m| m.len() > 256 * 1024);
    let mut options = std::fs::OpenOptions::new();
    options.create(true);
    if truncate {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    if let Ok(mut f) = options.open(file) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{secs}] {message}");
    }
}

pub fn emergency_restore() {
    if let Err(e) = cursors::restore_defaults() {
        log(&format!("no se pudo restaurar: {e}"));
    }
}

fn apply_pack(live: &mut Option<Live>, id: &str, size: u32) -> cursor_core::Result<()> {
    let pack = Pack::load(id)?;
    cursors::apply(&pack, size)?;
    set_live(live, pack.manifest.is_interactive().then(|| Live::new(pack, size)));
    Ok(())
}

fn set_live(live: &mut Option<Live>, value: Option<Live>) {
    *live = value;
    interact::post_listen(WINDOW.load(Ordering::SeqCst), live.is_some());
}

pub fn reapply() -> cursor_core::Result<()> {
    let mut live = apply_lock();
    let cfg = Config::load();
    match &cfg.active_pack {
        Some(id) => apply_pack(&mut live, id, cfg.size),
        None => {
            set_live(&mut live, None);
            cursors::restore_defaults()
        }
    }
}

pub fn apply_and_save(id: &str, size: u32) -> cursor_core::Result<()> {
    let mut live = apply_lock();
    apply_pack(&mut live, id, size)?;
    Config::update(|c| {
        c.active_pack = Some(id.to_string());
        c.size = size;
    })?;
    Ok(())
}

pub fn restore_and_save() -> cursor_core::Result<()> {
    let mut live = apply_lock();
    set_live(&mut live, None);
    cursors::restore_defaults()?;
    Config::update(|c| c.active_pack = None)?;
    Ok(())
}

pub fn sync_settings() -> cursor_core::Result<()> {
    let cfg = Config::load();
    let exe = std::env::current_exe().map_err(|e| CoreError::io("cursor-daemon.exe", e))?;
    autostart::set(cfg.start_with_windows, &exe)?;
    tray::post_refresh(WINDOW.load(Ordering::SeqCst));
    Ok(())
}

fn status(result: cursor_core::Result<()>) -> Response {
    let cfg = Config::load();
    let (ok, message) = match result {
        Ok(()) => (true, "ok".to_string()),
        Err(e) => {
            log(&e.to_string());
            (false, e.to_string())
        }
    };
    Response {
        ok,
        message,
        active_pack: cfg.active_pack,
        size: cfg.size,
    }
}

fn handle(request: Request) -> Response {
    let response = dispatch(request);
    tray::post_trim(WINDOW.load(Ordering::SeqCst));
    response
}

fn dispatch(request: Request) -> Response {
    match request {
        Request::GetStatus => status(Ok(())),
        Request::Reload => status(sync_settings().and_then(|()| reapply())),
        Request::ApplyPack { pack, size } => status(apply_and_save(&pack, size)),
        Request::RestoreDefault => status(restore_and_save()),
    }
}

pub fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(value) = args.iter().skip_while(|a| *a != "--autostart").nth(1) {
        let on = value == "on";
        Config::update(|c| c.start_with_windows = on).context("guardando ajustes")?;
        let exe = std::env::current_exe().context("ruta del ejecutable")?;
        autostart::set(on, &exe).context("registro de inicio")?;
        let _ = ipc::send(&Request::Reload);
        return Ok(());
    }

    let restore_only = std::env::args().any(|a| a == "--restore");
    if restore_only {
        let _ = ipc::send(&Request::RestoreDefault);
        cursors::restore_defaults().context("restaurando cursores")?;
        return Ok(());
    }

    let Some(_instance) = NamedMutex::try_lock("Local\\RustCursorDaemon")? else {
        return Ok(());
    };

    std::panic::set_hook(Box::new(|info| {
        emergency_restore();
        log(&format!("panic: {info}"));
    }));
    tray::install_crash_handlers();

    let _restore = RestoreOnDrop;

    let window = tray::create_window()?;
    WINDOW.store(window, Ordering::SeqCst);

    for result in [sync_settings(), reapply()] {
        if let Err(e) = result {
            log(&format!("al iniciar: {e}"));
        }
    }

    std::thread::Builder::new()
        .name("pipe".into())
        .stack_size(256 * 1024)
        .spawn(|| {
            if let Err(e) = ipc::serve(Arc::new(handle)) {
                log(&format!("servidor IPC: {e}"));
            }
        })
        .context("creando el hilo IPC")?;

    tray::message_loop()
}

struct RestoreOnDrop;

impl Drop for RestoreOnDrop {
    fn drop(&mut self) {
        emergency_restore();
    }
}
