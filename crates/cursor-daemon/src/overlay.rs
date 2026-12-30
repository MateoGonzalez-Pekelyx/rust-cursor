//! Ventana transparente, que no recibe clics, donde se dibujan los efectos.
//! Vive en el hilo de la ventana principal y solo existe si el paquete tiene efectos.
use cursor_core::effects::{rasterize, Effect, Form, Shape, Sim, Trigger};
use cursor_core::win::wide;
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL,
};
use windows_sys::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorInfo, KillTimer, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, CURSORINFO, CURSOR_SHOWING, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

pub const FRAME_TIMER: usize = 3;
const FRAME_MS: u32 = 15;
/// Sin movimiento se revisa igual: el puntero puede ocultarse o moverse sobre una ventana elevada.
const IDLE_MS: u32 = 100;
const MAX_SIDE: i32 = 768;

/// Las coordenadas del overlay son píxeles reales, sin cambiar el resto del programa.
struct Physical(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);

impl Physical {
    fn enter() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for Physical {
    fn drop(&mut self) {
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    side: i32,
}

impl Canvas {
    fn new(side: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = side;
            info.bmiHeader.biHeight = -side;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                side,
            })
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

struct Overlay {
    sim: Sim,
    window: HWND,
    canvas: Option<Canvas>,
    visible: bool,
    interval: u32,
    last: Option<(f32, f32)>,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.window) };
    }
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

fn create_window() -> Option<HWND> {
    let class = wide("RustCursorEffects");
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(DefWindowProcW);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        (!window.is_null()).then_some(window)
    }
}

pub fn configure(owner: HWND, effects: &[Effect]) {
    let _dpi = Physical::enter();
    unsafe { KillTimer(owner, FRAME_TIMER) };
    OVERLAY.with_borrow_mut(|slot| {
        *slot = None;
        if effects.is_empty() {
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL) };
            return;
        }
        if let Some(window) = create_window() {
            *slot = Some(Overlay {
                sim: Sim::new(effects),
                window,
                canvas: None,
                visible: false,
                interval: IDLE_MS,
                last: None,
            });
            unsafe {
                SetTimer(owner, FRAME_TIMER, IDLE_MS, None);
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            }
        } else {
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL) };
        }
    });
}

pub fn active() -> bool {
    OVERLAY.with_borrow(Option::is_some)
}

fn pointer_position() -> Option<(f32, f32)> {
    let mut info: CURSORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
    let ok = unsafe { GetCursorInfo(&mut info) } != 0;
    // Los reproductores de video y algunos editores lo ocultan poniendo un cursor nulo.
    (ok && info.flags == CURSOR_SHOWING && !info.hCursor.is_null())
        .then_some((info.ptScreenPos.x as f32, info.ptScreenPos.y as f32))
}

/// Se llama con cada movimiento o clic.
pub fn input(owner: HWND, press: bool, release: bool) {
    let _dpi = Physical::enter();
    OVERLAY.with_borrow_mut(|slot| {
        let Some(overlay) = slot.as_mut() else { return };
        let now = unsafe { GetTickCount64() };
        let at = pointer_position();
        if let Some((x, y)) = at {
            if press {
                overlay.sim.click(Trigger::Press, x, y, now);
            }
            if release {
                overlay.sim.click(Trigger::Release, x, y, now);
            }
        }
        overlay.pace(owner, FRAME_MS);
    });
}

pub fn frame(owner: HWND) {
    let _dpi = Physical::enter();
    OVERLAY.with_borrow_mut(|slot| {
        let Some(overlay) = slot.as_mut() else {
            unsafe { KillTimer(owner, FRAME_TIMER) };
            return;
        };
        let now = unsafe { GetTickCount64() };
        let at = pointer_position();
        let moved = at != overlay.last;
        overlay.last = at;
        overlay.sim.pointer(at, now);
        let busy = moved || overlay.sim.animating();
        // Un cuadro extra al frenar, para borrar lo último que quedó dibujado.
        if busy || overlay.interval == FRAME_MS {
            let shapes = overlay.sim.shapes(now);
            overlay.draw(&shapes, at);
        } else if overlay.visible {
            overlay.raise();
        }
        overlay.pace(owner, if busy { FRAME_MS } else { IDLE_MS });
        if !busy && !overlay.sim.has_glow() {
            overlay.canvas = None;
        }
    });
}

impl Overlay {
    fn pace(&mut self, owner: HWND, interval: u32) {
        if self.interval != interval {
            self.interval = interval;
            unsafe { SetTimer(owner, FRAME_TIMER, interval, None) };
        }
    }

    /// La barra de tareas también es «siempre arriba»: hay que volver a ponerse encima.
    fn raise(&self) {
        unsafe {
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn hide(&mut self) {
        if self.visible {
            unsafe { ShowWindow(self.window, SW_HIDE) };
            self.visible = false;
        }
    }

    fn draw(&mut self, shapes: &[Shape], pointer: Option<(f32, f32)>) {
        if shapes.is_empty() {
            self.hide();
            return;
        }
        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut include = |x: f32, y: f32, pad: f32| {
            left = left.min(x - pad);
            top = top.min(y - pad);
            right = right.max(x + pad);
            bottom = bottom.max(y + pad);
        };
        for s in shapes {
            match &s.form {
                Form::Stroke(nodes) => nodes.iter().for_each(|n| include(n.x, n.y, n.r + 2.0)),
                Form::Ring(w) => include(s.x, s.y, s.r + *w as f32 + 2.0),
                _ => include(s.x, s.y, s.r + 2.0),
            }
        }
        // Si la zona es enorme, se prioriza lo que rodea al puntero.
        let (px, py) = pointer.unwrap_or(((left + right) / 2.0, (top + bottom) / 2.0));
        let limit = MAX_SIDE as f32;
        if right - left > limit {
            left = (px - limit / 2.0).clamp(left, right - limit);
            right = left + limit;
        }
        if bottom - top > limit {
            top = (py - limit / 2.0).clamp(top, bottom - limit);
            bottom = top + limit;
        }
        let (x, y) = (left.floor() as i32, top.floor() as i32);
        let width = (right.ceil() as i32 - x).clamp(1, MAX_SIDE);
        let height = (bottom.ceil() as i32 - y).clamp(1, MAX_SIDE);
        let needed = (width.max(height) + 63) / 64 * 64;
        if self.canvas.as_ref().is_none_or(|c| c.side < needed) {
            self.canvas = Canvas::new(needed.min(MAX_SIDE));
        }
        let Some(canvas) = &self.canvas else { return };
        let side = canvas.side as usize;
        // SAFETY: la sección DIB tiene exactamente side * side píxeles de 32 bits.
        let pixels = unsafe { std::slice::from_raw_parts_mut(canvas.bits, side * side) };
        pixels.fill(0);
        rasterize(shapes, pixels, side, side, x as f32, y as f32);

        let position = POINT { x, y };
        let size = SIZE { cx: width, cy: height };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                self.window,
                std::ptr::null_mut(),
                &position,
                &size,
                canvas.dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
        self.raise();
        self.visible = true;
    }
}
