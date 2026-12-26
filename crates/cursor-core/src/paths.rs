use crate::{CoreError, Result};
use std::path::{Path, PathBuf};

pub fn root() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os("RUSTCURSOR_HOME") {
        return Ok(PathBuf::from(home));
    }
    let appdata = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .ok_or_else(|| CoreError::Config("la variable APPDATA no está definida".into()))?;
    Ok(PathBuf::from(appdata).join("RustCursor"))
}

pub fn ensure_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(|e| CoreError::io(path, e))
}

fn sub(name: &str) -> Result<PathBuf> {
    let dir = root()?.join(name);
    ensure_dir(&dir)?;
    Ok(dir)
}

pub fn packs_dir() -> Result<PathBuf> {
    sub("packs")
}

pub fn cache_dir() -> Result<PathBuf> {
    sub("cache")
}

pub fn tmp_dir() -> Result<PathBuf> {
    sub("tmp")
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    result.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        CoreError::io(path, e)
    })
}
