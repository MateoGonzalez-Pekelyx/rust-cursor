use super::{last_error, wide};
use crate::{format, packs::Pack, Result, Role};
use std::path::Path;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyCursor, LoadCursorFromFileW, LoadImageW, SetSystemCursor, SystemParametersInfoW, HCURSOR, IMAGE_CURSOR,
    LR_LOADFROMFILE, SPI_SETCURSORS,
};

struct Owned(HCURSOR);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DestroyCursor(self.0) };
        }
    }
}

fn load(path: &Path, size: u32) -> Result<Owned> {
    format::validate_file(path)?;
    let w = wide(path);
    let handle = if size == 0 {
        unsafe { LoadCursorFromFileW(w.as_ptr()) }
    } else {
        let px = size.clamp(16, 256) as i32;

        unsafe { LoadImageW(std::ptr::null_mut(), w.as_ptr(), IMAGE_CURSOR, px, px, LR_LOADFROMFILE) }
    };
    if handle.is_null() {
        return Err(last_error("LoadCursorFromFileW"));
    }
    Ok(Owned(handle))
}

pub fn restore_defaults() -> Result<()> {
    if unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0) } == 0 {
        return Err(last_error("SystemParametersInfoW"));
    }
    Ok(())
}

pub fn set_one(path: &Path, size: u32, role: Role) -> Result<()> {
    let mut cursor = load(path, size)?;
    if unsafe { SetSystemCursor(cursor.0, role.ocr_id()) } == 0 {
        return Err(last_error("SetSystemCursor"));
    }
    cursor.0 = std::ptr::null_mut();
    Ok(())
}

pub fn apply(pack: &Pack, size: u32) -> Result<()> {
    pack.validate()?;
    let mut loaded = Vec::new();
    for role in Role::ALL {
        if let Some(path) = pack.file(role) {
            loaded.push((role, load(&path, size)?));
        }
    }

    restore_defaults()?;
    for (role, mut cursor) in loaded {
        if unsafe { SetSystemCursor(cursor.0, role.ocr_id()) } == 0 {
            let error = last_error("SetSystemCursor");
            let _ = restore_defaults();
            return Err(error);
        }
        cursor.0 = std::ptr::null_mut();
    }
    Ok(())
}
