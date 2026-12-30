use crate::effects::Effect;
use crate::interaction::{Interaction, State};
use crate::{format, paths, CoreError, Result, Role};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "pack.toml";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub source: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default)]
    pub favorite: bool,

    pub files: BTreeMap<Role, String>,

    #[serde(default, skip_serializing_if = "Interaction::is_default")]
    pub interaction: Interaction,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<State, BTreeMap<Role, String>>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
}

impl Manifest {
    pub fn all_files(&self) -> impl Iterator<Item = &String> {
        self.files.values().chain(self.states.values().flat_map(|m| m.values()))
    }

    pub fn state_file(&self, state: State, role: Role) -> Option<&String> {
        self.states.get(&state).and_then(|m| m.get(&role))
    }

    /// Si el daemon tiene que escuchar el mouse para este paquete.
    pub fn is_interactive(&self) -> bool {
        !self.effects.is_empty() || self.states.values().any(|m| !m.is_empty())
    }
}

#[derive(Debug, Clone)]
pub struct Pack {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Manifest,
}

pub fn is_safe_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

impl Pack {
    pub fn load_from(packs: &Path, id: &str) -> Result<Pack> {
        if !is_safe_name(id) {
            return Err(CoreError::Pack(format!("identificador no válido: {id}")));
        }
        let dir = packs.join(id);
        let path = dir.join(MANIFEST);
        let text = std::fs::read_to_string(&path).map_err(|e| CoreError::io(&path, e))?;
        let manifest: Manifest = toml::from_str(&text).map_err(|e| CoreError::Pack(e.to_string()))?;
        if manifest.all_files().any(|f| !is_safe_name(f)) {
            return Err(CoreError::Pack(format!("{id}: rutas no permitidas en pack.toml")));
        }
        Ok(Pack {
            id: id.to_string(),
            dir,
            manifest,
        })
    }

    pub fn load(id: &str) -> Result<Pack> {
        Self::load_from(&paths::packs_dir()?, id)
    }

    pub fn file(&self, role: Role) -> Option<PathBuf> {
        self.manifest.files.get(&role).map(|f| self.dir.join(f))
    }

    pub fn thumbnail(&self) -> Option<PathBuf> {
        self.file(Role::Normal)
            .or_else(|| self.manifest.files.values().next().map(|f| self.dir.join(f)))
    }

    pub fn save_manifest(&self) -> Result<()> {
        let text = toml::to_string_pretty(&self.manifest).map_err(|e| CoreError::Pack(e.to_string()))?;
        paths::atomic_write(&self.dir.join(MANIFEST), text.as_bytes())
    }

    pub fn validate(&self) -> Result<()> {
        if self.manifest.files.is_empty() {
            return Err(CoreError::Pack(format!("{}: sin cursores", self.id)));
        }
        for file in self.manifest.all_files() {
            format::validate_file(&self.dir.join(file))?;
        }
        Ok(())
    }
}

pub fn list() -> Result<Vec<Pack>> {
    let dir = paths::packs_dir()?;
    let entries = std::fs::read_dir(&dir).map_err(|e| CoreError::io(&dir, e))?;
    let mut packs: Vec<Pack> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| Pack::load_from(&dir, e.file_name().to_str()?).ok())
        .collect();
    packs.sort_by_key(|p| p.manifest.name.to_lowercase());
    Ok(packs)
}

pub fn delete(id: &str) -> Result<()> {
    let pack = Pack::load(id)?;
    std::fs::remove_dir_all(&pack.dir).map_err(|e| CoreError::io(&pack.dir, e))
}

pub fn edit(id: &str, change: impl FnOnce(&mut Manifest)) -> Result<()> {
    let mut pack = Pack::load(id)?;
    change(&mut pack.manifest);
    if pack.manifest.name.trim().is_empty() {
        return Err(CoreError::Pack("el nombre no puede estar vacío".into()));
    }
    pack.save_manifest()
}

pub fn upsert_role(name: &str, role: Role, data: &[u8]) -> Result<String> {
    let ext = match format::validate(data)? {
        format::Kind::Cur => "cur",
        format::Kind::Ani => "ani",
    };
    let dir = paths::packs_dir()?;
    let mut pack = match list()?.into_iter().find(|p| p.manifest.name == name) {
        Some(p) => p,
        None => {
            let id = unique_id(&dir, name);
            let path = dir.join(&id);
            paths::ensure_dir(&path)?;
            let manifest = Manifest {
                name: name.to_string(),
                source: "creado".into(),
                folder: None,
                favorite: false,
                files: BTreeMap::new(),
                ..Manifest::default()
            };
            Pack {
                id,
                dir: path,
                manifest,
            }
        }
    };
    let file = format!("{role:?}.{ext}").to_lowercase();
    paths::atomic_write(&pack.dir.join(&file), data)?;
    pack.manifest.files.insert(role, file);
    pack.save_manifest()?;
    Ok(pack.id)
}

pub fn duplicate(id: &str, suffix: &str) -> Result<String> {
    let source = Pack::load(id)?;
    let taken: Vec<String> = list()?.into_iter().map(|p| p.manifest.name).collect();
    let mut name = format!("{} ({suffix})", source.manifest.name);
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{} ({suffix} {n})", source.manifest.name);
        n += 1;
    }
    let dir = paths::packs_dir()?;
    let new_id = unique_id(&dir, &name);
    let target = dir.join(&new_id);
    paths::ensure_dir(&target)?;
    for file in source.manifest.all_files() {
        let from = source.dir.join(file);
        std::fs::copy(&from, target.join(file)).map_err(|e| CoreError::io(&from, e))?;
    }
    let mut manifest = source.manifest;
    manifest.name = name;
    manifest.source = "mezcla".into();
    Pack {
        id: new_id.clone(),
        dir: target,
        manifest,
    }
    .save_manifest()?;
    Ok(new_id)
}

pub fn set_role(id: &str, role: Role, data: Option<&[u8]>) -> Result<()> {
    let mut pack = Pack::load(id)?;
    let old = pack.manifest.files.remove(&role);
    let stale: Vec<String> = pack
        .manifest
        .states
        .values_mut()
        .filter_map(|m| m.remove(&role))
        .collect();
    pack.manifest.states.retain(|_, m| !m.is_empty());
    if let Some(data) = data {
        let ext = match format::validate(data)? {
            format::Kind::Cur => "cur",
            format::Kind::Ani => "ani",
        };

        let mut file = format!("{role:?}.{ext}").to_lowercase();
        let mut n = 2;
        while pack.manifest.files.values().any(|f| f.eq_ignore_ascii_case(&file)) {
            file = format!("{role:?}-{n}.{ext}").to_lowercase();
            n += 1;
        }
        paths::atomic_write(&pack.dir.join(&file), data)?;
        pack.manifest.files.insert(role, file);
    } else if pack.manifest.files.is_empty() {
        return Err(CoreError::Pack("el paquete necesita al menos un cursor".into()));
    }
    pack.save_manifest()?;
    for file in stale {
        let _ = std::fs::remove_file(pack.dir.join(file));
    }
    if let Some(old) = old {
        if !pack.manifest.files.values().any(|f| f.eq_ignore_ascii_case(&old)) {
            let _ = std::fs::remove_file(pack.dir.join(old));
        }
    }
    Ok(())
}

pub fn set_state(id: &str, role: Role, state: State, data: &[u8]) -> Result<()> {
    let mut pack = Pack::load(id)?;
    let ext = match format::validate(data)? {
        format::Kind::Cur => "cur",
        format::Kind::Ani => "ani",
    };
    let file = format!("{role:?}-{state:?}.{ext}").to_lowercase();
    paths::atomic_write(&pack.dir.join(&file), data)?;
    let old = pack
        .manifest
        .states
        .entry(state)
        .or_default()
        .insert(role, file.clone());
    pack.save_manifest()?;
    if let Some(old) = old.filter(|o| !o.eq_ignore_ascii_case(&file)) {
        let _ = std::fs::remove_file(pack.dir.join(old));
    }
    Ok(())
}

pub fn unique_id(packs: &Path, name: &str) -> String {
    let mut slug: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    slug = slug.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");

    let base = format!("p-{}", if slug.is_empty() { "pack" } else { &slug });
    let mut id = base.clone();
    let mut n = 2;
    while packs.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_keeps_original() -> Result<()> {
        let home = std::env::temp_dir().join(format!("rc-mix-{}", std::process::id()));
        std::env::set_var("RUSTCURSOR_HOME", &home);
        let bitmap = format::Bitmap {
            width: 32,
            height: 32,
            hot_x: 0,
            hot_y: 0,
            rgba: vec![255; 32 * 32 * 4],
        };
        let data = format::encode_cur(&bitmap)?;
        let id = upsert_role("Base", Role::Normal, &data)?;
        let copy = duplicate(&id, "mezcla")?;
        set_role(&copy, Role::Hand, Some(&data))?;
        set_role(&copy, Role::Normal, None)?;
        assert_eq!(Pack::load(&id)?.manifest.files.len(), 1);
        assert!(Pack::load(&id)?.validate().is_ok());
        assert_eq!(Pack::load(&copy)?.manifest.name, "Base (mezcla)");
        assert!(Pack::load(&copy)?.file(Role::Normal).is_none());
        assert!(set_role(&copy, Role::Hand, None).is_err());
        set_state(&copy, Role::Hand, State::Pressed, &data)?;
        let second = duplicate(&copy, "otra")?;
        assert!(Pack::load(&second)?.manifest.is_interactive());
        assert!(Pack::load(&second)?.validate().is_ok());
        set_role(&second, Role::Hand, Some(&data))?;
        assert!(!Pack::load(&second)?.manifest.is_interactive());
        let _ = std::fs::remove_dir_all(home);
        Ok(())
    }
}
