use serde::{Deserialize, Serialize};

pub const PIPE_NAME: &str = r"\\.\pipe\rust-cursor-ipc";
pub const MAX_MESSAGE: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd")]
pub enum Request {
    Reload,
    ApplyPack { pack: String, size: u32 },
    RestoreDefault,
    GetStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub active_pack: Option<String>,
    #[serde(default)]
    pub size: u32,
}

#[cfg(windows)]
pub use crate::win::pipe::{send, serve};
