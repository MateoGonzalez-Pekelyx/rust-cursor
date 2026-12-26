pub mod autostart;
pub mod cursors;
pub mod pipe;

use crate::{CoreError, Result};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref()
        .encode_wide()
        .filter(|&c| c != 0)
        .chain(std::iter::once(0))
        .collect()
}

pub fn last_error(call: &'static str) -> CoreError {
    CoreError::Win32 {
        call,
        code: unsafe { GetLastError() },
    }
}

pub fn focus_window(title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};
    let title = wide(title);

    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

pub struct NamedMutex(HANDLE);

impl NamedMutex {
    fn create(name: &str) -> Result<HANDLE> {
        let name = wide(name);

        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(last_error("CreateMutexW"));
        }
        Ok(handle)
    }

    fn acquire(name: &str, timeout_ms: u32) -> Result<Option<Self>> {
        let handle = Self::create(name)?;

        match unsafe { WaitForSingleObject(handle, timeout_ms) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Self(handle))),
            _ => {
                unsafe { CloseHandle(handle) };
                Ok(None)
            }
        }
    }

    pub fn lock(name: &str) -> Result<Self> {
        Self::acquire(name, 5000)?.ok_or_else(|| CoreError::Config("configuración bloqueada por otro proceso".into()))
    }

    pub fn try_lock(name: &str) -> Result<Option<Self>> {
        Self::acquire(name, 0)
    }
}

impl Drop for NamedMutex {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
