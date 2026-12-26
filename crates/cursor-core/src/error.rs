use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("error de E/S en {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("cursor inválido: {0}")]
    Format(String),
    #[error("configuración: {0}")]
    Config(String),
    #[error("paquete: {0}")]
    Pack(String),
    #[error("Windows: {call} falló (código {code})")]
    Win32 { call: &'static str, code: u32 },
    #[error("red: {0}")]
    Network(String),
    #[error("comunicación con el daemon: {0}")]
    Ipc(String),
    #[error("imagen: {0}")]
    Image(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

impl CoreError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        CoreError::Io {
            path: path.into(),
            source,
        }
    }
}
