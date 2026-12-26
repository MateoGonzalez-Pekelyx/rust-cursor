use crate::{paths, CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub active_pack: Option<String>,

    pub size: u32,
    pub start_with_windows: bool,
    pub hotkeys: bool,
    pub catalogs: Vec<String>,

    pub folders: Vec<String>,

    pub profiles: Vec<Profile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub name: String,
    pub pack: String,
    #[serde(default)]
    pub size: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            active_pack: None,
            size: 0,
            start_with_windows: false,
            hotkeys: true,
            catalogs: Vec::new(),
            folders: Vec::new(),
            profiles: Vec::new(),
        }
    }
}

const MAIN: &str = "config.toml";
const BACKUP: &str = "config.bak.toml";

fn read(path: &Path) -> Result<Config> {
    let text = std::fs::read_to_string(path).map_err(|e| CoreError::io(path, e))?;
    toml::from_str(&text).map_err(|e| CoreError::Config(e.to_string()))
}

impl Config {
    pub fn load() -> Config {
        paths::root().map(|r| Self::load_from(&r)).unwrap_or_default()
    }

    pub fn load_from(dir: &Path) -> Config {
        read(&dir.join(MAIN))
            .or_else(|_| read(&dir.join(BACKUP)))
            .unwrap_or_default()
    }

    pub fn save_to(&self, dir: &Path) -> Result<()> {
        paths::ensure_dir(dir)?;
        let text = toml::to_string_pretty(self).map_err(|e| CoreError::Config(e.to_string()))?;
        let main = dir.join(MAIN);

        if read(&main).is_ok() {
            if let Ok(old) = std::fs::read(&main) {
                paths::atomic_write(&dir.join(BACKUP), &old)?;
            }
        }
        paths::atomic_write(&main, text.as_bytes())
    }

    pub fn update(change: impl FnOnce(&mut Config)) -> Result<Config> {
        #[cfg(windows)]
        let _lock = crate::win::NamedMutex::lock("Local\\RustCursorConfig")?;
        let dir = paths::root()?;
        let mut cfg = Self::load_from(&dir);
        change(&mut cfg);
        cfg.save_to(&dir)?;
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_from_backup() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("rc-cfg-{}", std::process::id()));
        let mut c = Config {
            size: 48,
            ..Config::default()
        };
        c.profiles.push(Profile {
            name: "a".into(),
            pack: "p".into(),
            size: 32,
        });
        c.save_to(&dir)?;
        c.size = 64;
        c.save_to(&dir)?;
        assert_eq!(Config::load_from(&dir), c);
        std::fs::write(dir.join(MAIN), "{{{ roto").map_err(|e| CoreError::io(&dir, e))?;
        assert_eq!(Config::load_from(&dir).size, 48);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
