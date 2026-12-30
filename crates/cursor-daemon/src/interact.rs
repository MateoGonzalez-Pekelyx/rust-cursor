//! Cambia el cursor según el clic y el arrastre. Usa Raw Input: sin hooks ni inyección,
//! y solo escucha cuando el paquete activo tiene estados.
use crate::{app, overlay};
use cursor_core::interaction::{change, Phase, State};
use cursor_core::packs::Pack;
use cursor_core::win::cursors;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
    RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, KillTimer, PostMessageW, SetTimer, SM_CXDRAG, SM_CYDRAG, SM_SWAPBUTTON, WM_APP,
};

pub const WM_LISTEN: u32 = WM_APP + 4;
pub const RELEASE_TIMER: usize = 2;

const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const MIDDLE: u8 = 4;

pub struct Live {
    pack: Pack,
    size: u32,
    phase: Phase,
    held: u8,
    origin: POINT,
}

impl Live {
    pub fn new(pack: Pack, size: u32) -> Self {
        Self {
            pack,
            size,
            phase: None,
            held: 0,
            origin: POINT { x: 0, y: 0 },
        }
    }

    fn show(&mut self, phase: Phase) {
        if phase == self.phase {
            return;
        }
        let todo = change(&self.pack.manifest, self.phase, phase);
        self.phase = phase;
        if todo.reset {
            if let Err(e) = cursors::apply(&self.pack, self.size) {
                app::log(&e.to_string());
            }
        }
        for (role, file) in todo.set {
            if let Err(e) = cursors::set_one(&self.pack.dir.join(file), self.size, role) {
                app::log(&e.to_string());
            }
        }
    }

    fn release(&mut self, hwnd: HWND) {
        self.held = 0;
        if self.pack.manifest.states.contains_key(&State::Released) {
            self.show(Some(State::Released));
            let ms = self.pack.manifest.interaction.release_ms.clamp(50, 5000);
            unsafe { SetTimer(hwnd, RELEASE_TIMER, ms, None) };
        } else {
            self.show(None);
        }
    }
}

pub fn post_listen(window: isize, on: bool) {
    if window != 0 {
        unsafe { PostMessageW(window as HWND, WM_LISTEN, usize::from(on), 0) };
    }
}

pub fn listen(hwnd: HWND, on: bool) {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { hwnd } else { std::ptr::null_mut() },
    };
    let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    if unsafe { RegisterRawInputDevices(&device, 1, size) } == 0 && on {
        app::log("no se pudo escuchar el mouse");
    }
    let effects = app::apply_lock()
        .as_ref()
        .filter(|_| on)
        .map(|live| live.pack.manifest.effects.clone())
        .unwrap_or_default();
    overlay::configure(hwnd, &effects);
}

/// Botones lógicos que cambiaron: (apretados, soltados).
fn buttons(flags: u16) -> (u8, u8) {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (first, second) = if swapped { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
    let (mut down, mut up) = (0, 0);
    for (bit, button) in [(0, first), (2, second), (4, MIDDLE)] {
        if flags & (1 << bit) != 0 {
            down |= button;
        }
        if flags & (1 << (bit + 1)) != 0 {
            up |= button;
        }
    }
    (down, up)
}

fn any_physically_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        .any(|k| unsafe { GetAsyncKeyState(i32::from(k)) } < 0)
}

/// Devuelve `true` si cambió algo y conviene recortar memoria más tarde.
pub fn on_input(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut raw: RAWINPUT = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    let read = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            std::ptr::from_mut(&mut raw).cast(),
            &mut size,
            header,
        )
    };
    if read == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE {
        return false;
    }
    let flags = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags };
    let (down, up) = buttons(flags);

    let mut guard = app::apply_lock();
    let Some(live) = guard.as_mut() else { return false };
    let settings = live.pack.manifest.interaction;
    let mut wanted = LEFT;
    if settings.right_click {
        wanted |= RIGHT;
    }
    if settings.middle_click {
        wanted |= MIDDLE;
    }
    let before = live.phase;
    let was_held = live.held;

    if down & wanted != 0 {
        unsafe {
            KillTimer(hwnd, RELEASE_TIMER);
            GetCursorPos(&mut live.origin);
        }
        live.held |= down & wanted;
        live.show(Some(State::Pressed));
    }
    if live.held != 0 {
        if up != 0 {
            live.held &= !up;
            if live.held == 0 {
                live.release(hwnd);
            }
        } else if down == 0 {
            if !any_physically_down() {
                live.release(hwnd);
            } else if live.phase == Some(State::Pressed) {
                let mut now = POINT { x: 0, y: 0 };
                let (dx, dy) = unsafe {
                    GetCursorPos(&mut now);
                    (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG))
                };
                if (now.x - live.origin.x).abs() > dx || (now.y - live.origin.y).abs() > dy {
                    live.show(Some(State::Dragging));
                }
            }
        }
    }
    overlay::input(hwnd, down & wanted != 0, up & (was_held | (down & wanted)) != 0);
    before != live.phase
}

pub fn on_timer(hwnd: HWND) {
    unsafe { KillTimer(hwnd, RELEASE_TIMER) };
    if let Some(live) = app::apply_lock().as_mut() {
        if live.phase == Some(State::Released) {
            live.show(None);
        }
    }
}
