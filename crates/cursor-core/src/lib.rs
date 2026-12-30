pub mod config;
pub mod effects;
pub mod error;
pub mod format;
pub mod interaction;
pub mod ipc;
pub mod packs;
pub mod paths;
pub mod roles;

#[cfg(windows)]
pub mod win;

#[cfg(feature = "sources")]
pub mod convert;
#[cfg(feature = "sources")]
pub mod importer;
#[cfg(feature = "sources")]
pub mod inf;
#[cfg(feature = "sources")]
pub mod sources;
#[cfg(feature = "sources")]
pub mod xcursor;

pub use error::{CoreError, Result};
pub use roles::Role;
