use crate::{app, interact, overlay};
use anyhow::{bail, Result};
use cursor_core::config::Config;
use cursor_core::packs;
use cursor_core::win::wide;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const WM_REFRESH: u32 = WM_APP + 2;
const WM_TRIM: u32 = WM_APP + 3;

const TRIM_TIMER: usize = 1;
const TRIM_DELAY_MS: u32 = 3000;

const ID_OPEN: usize = 1;
const ID_APPLY: usize = 2;
const ID_RESTORE: usize = 3;
const ID_AUTOSTART: usize = 4;
const ID_EXIT: usize = 5;
const ID_PROFILE: usize = 100;

const HK_RESTORE: i32 = 1;
const HK_APPLY: i32 = 2;
const HK_PROFILE: i32 = 10;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

fn schedule_trim(hwnd: HWND) {
    unsafe { SetTimer(hwnd, TRIM_TIMER, TRIM_DELAY_MS, None) };
}

fn trim_memory() {
    // Con efectos activos, vaciar la memoria los haría tartamudear.
    if overlay::active() {
        return;
    }
    unsafe { SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0) };
}

fn report(result: cursor_core::Result<()>) {
    if let Err(e) = result {
        app::log(&e.to_string());
    }
}

unsafe extern "system" fn on_exception(_: *const EXCEPTION_POINTERS) -> i32 {
    app::emergency_restore();
    0
}

unsafe extern "system" fn on_console(_: u32) -> i32 {
    app::emergency_restore();
    0
}

pub fn install_crash_handlers() {
    unsafe {
        SetUnhandledExceptionFilter(Some(on_exception));
        SetConsoleCtrlHandler(Some(on_console), 1);
    }
}

fn icon() -> HICON {
    let own = unsafe { LoadIconW(GetModuleHandleW(std::ptr::null()), std::ptr::without_provenance(1)) };
    if !own.is_null() {
        return own;
    }

    unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
}

fn notify(hwnd: HWND, action: u32) {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    static ICON: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    data.hIcon = *ICON.get_or_init(|| icon() as isize) as HICON;
    let cfg = Config::load();
    let name = cfg
        .active_pack
        .and_then(|id| packs::Pack::load(&id).ok())
        .map(|p| p.manifest.name);
    let tip = wide(format!(
        "RustCursor · {}",
        name.as_deref().unwrap_or("cursores de Windows")
    ));
    let len = tip.len().min(data.szTip.len() - 1);
    for (dst, src) in data.szTip.iter_mut().zip(tip.iter().take(len)) {
        *dst = *src;
    }

    unsafe { Shell_NotifyIconW(action, &data) };
}

fn register_hotkeys(hwnd: HWND) {
    let enabled = Config::load().hotkeys;
    let keys = [
        (HK_RESTORE, 'R'),
        (HK_APPLY, 'A'),
        (HK_PROFILE, '1'),
        (HK_PROFILE + 1, '2'),
        (HK_PROFILE + 2, '3'),
    ];
    for (id, key) in keys {
        unsafe {
            UnregisterHotKey(hwnd, id);
            if enabled && RegisterHotKey(hwnd, id, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, key as u32) == 0 {
                app::log(&format!("atajo Ctrl+Alt+Shift+{key} ocupado por otra aplicación"));
            }
        }
    }
}

fn open_ui() {
    let result =
        std::env::current_exe().and_then(|exe| std::process::Command::new(exe.with_file_name("cursor-ui.exe")).spawn());
    if let Err(e) = result {
        app::log(&format!("no se pudo abrir la interfaz: {e}"));
    }
}

fn apply_profile(index: usize) {
    if let Some(p) = Config::load().profiles.get(index) {
        report(app::apply_and_save(&p.pack, p.size));
    }
}

fn show_menu(hwnd: HWND) {
    let cfg = Config::load();

    let command = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let add = |id: usize, text: &str, flags: u32| {
            let text = wide(text);
            AppendMenuW(menu, MF_STRING | flags, id, text.as_ptr());
        };
        add(ID_OPEN, "Abrir RustCursor", 0);
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        for (i, p) in cfg.profiles.iter().take(20).enumerate() {
            add(ID_PROFILE + i, &format!("Perfil: {}", p.name.replace('&', "&&")), 0);
        }
        add(ID_APPLY, "Reaplicar paquete activo", 0);
        add(ID_RESTORE, "Restaurar cursor de Windows", 0);
        add(
            ID_AUTOSTART,
            "Iniciar con Windows",
            if cfg.start_with_windows { MF_CHECKED } else { 0 },
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(ID_EXIT, "Salir (restaura cursores)", 0);
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        command as usize
    };
    match command {
        ID_OPEN => open_ui(),
        ID_APPLY => report(app::reapply()),
        ID_RESTORE => report(app::restore_and_save()),
        ID_AUTOSTART => {
            report(Config::update(|c| c.start_with_windows = !c.start_with_windows).and_then(|_| app::sync_settings()))
        }

        ID_EXIT => unsafe {
            DestroyWindow(hwnd);
        },
        n if n >= ID_PROFILE => apply_profile(n - ID_PROFILE),
        _ => return,
    }
    notify(hwnd, NIM_MODIFY);
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match lparam as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                WM_LBUTTONDBLCLK => open_ui(),
                _ => return 0,
            }
            schedule_trim(hwnd);
            0
        }
        WM_REFRESH => {
            register_hotkeys(hwnd);
            notify(hwnd, NIM_MODIFY);
            schedule_trim(hwnd);
            0
        }
        WM_TRIM => {
            schedule_trim(hwnd);
            0
        }
        WM_TIMER if wparam == TRIM_TIMER => {
            KillTimer(hwnd, TRIM_TIMER);
            trim_memory();
            0
        }
        WM_HOTKEY => {
            match wparam as i32 {
                HK_RESTORE => report(app::restore_and_save()),
                HK_APPLY => report(app::reapply()),
                n => apply_profile(usize::try_from(n - HK_PROFILE).unwrap_or(usize::MAX)),
            }
            notify(hwnd, NIM_MODIFY);
            schedule_trim(hwnd);
            0
        }
        WM_QUERYENDSESSION => {
            app::emergency_restore();
            1
        }
        WM_ENDSESSION => {
            if wparam == 0 {
                report(app::reapply());
            } else {
                app::emergency_restore();
            }
            0
        }
        WM_DISPLAYCHANGE => {
            report(app::reapply());
            schedule_trim(hwnd);
            0
        }
        WM_DESTROY => {
            notify(hwnd, NIM_DELETE);
            app::emergency_restore();
            PostQuitMessage(0);
            0
        }
        interact::WM_LISTEN => {
            interact::listen(hwnd, wparam != 0);
            0
        }
        WM_INPUT => {
            if interact::on_input(hwnd, lparam) {
                schedule_trim(hwnd);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER if wparam == interact::RELEASE_TIMER => {
            interact::on_timer(hwnd);
            schedule_trim(hwnd);
            0
        }
        WM_TIMER if wparam == overlay::FRAME_TIMER => {
            overlay::frame(hwnd);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            notify(hwnd, NIM_ADD);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn create_window() -> Result<isize> {
    let class = wide("RustCursorDaemonWindow");
    let created = wide("TaskbarCreated");

    let hwnd = unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(created.as_ptr()), Ordering::Relaxed);
        let instance = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        if RegisterClassW(&wc) == 0 {
            bail!("RegisterClassW falló");
        }
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        bail!("CreateWindowExW falló");
    }
    register_hotkeys(hwnd);
    notify(hwnd, NIM_ADD);
    schedule_trim(hwnd);
    Ok(hwnd as isize)
}

pub fn post_refresh(window: isize) {
    if window != 0 {
        unsafe { PostMessageW(window as HWND, WM_REFRESH, 0, 0) };
    }
}

pub fn post_trim(window: isize) {
    if window != 0 {
        unsafe { PostMessageW(window as HWND, WM_TRIM, 0, 0) };
    }
}

pub fn message_loop() -> Result<()> {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        loop {
            match GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) {
                0 => return Ok(()),
                -1 => bail!("GetMessageW falló"),
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}
