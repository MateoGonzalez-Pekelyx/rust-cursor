use crate::format::{self, MAX_FILE_BYTES};
use crate::packs::{self, Manifest, Pack};
use crate::{inf, paths, CoreError, Result, Role};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_ENTRIES: usize = 5000;
const MAX_TOTAL_BYTES: u64 = 300 * 1024 * 1024;
const MAX_DEPTH: usize = 8;

pub struct Staging(pub PathBuf);

impl Staging {
    pub fn new() -> Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = paths::tmp_dir()?.join(format!(
            "{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        paths::ensure_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub installed: Vec<String>,
    pub warnings: Vec<String>,
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn wanted(path: &Path) -> bool {
    matches!(extension(path).as_str(), "cur" | "ani" | "inf") || is_manifest(path)
}

fn is_manifest(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(packs::MANIFEST))
}

fn stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("pack").to_string()
}

pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<()> {
    let zerr = |e: zip::result::ZipError| CoreError::Pack(format!("ZIP: {e}"));
    let file = fs::File::open(zip_path).map_err(|e| CoreError::io(zip_path, e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(zerr)?;
    if archive.len() > MAX_ENTRIES {
        return Err(CoreError::Pack("el ZIP tiene demasiados archivos".into()));
    }
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(zerr)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() || !wanted(&relative) {
            continue;
        }
        let mut data = Vec::new();
        (&mut entry)
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|e| CoreError::io(zip_path, e))?;
        total += data.len() as u64;
        if data.len() as u64 > MAX_FILE_BYTES || total > MAX_TOTAL_BYTES {
            return Err(CoreError::Pack("el ZIP excede los límites de tamaño".into()));
        }
        let out = dest.join(&relative);
        if let Some(parent) = out.parent() {
            paths::ensure_dir(parent)?;
        }
        fs::write(&out, data).map_err(|e| CoreError::io(&out, e))?;
    }
    Ok(())
}

fn scan(dir: &Path, depth: usize, count: &mut usize, out: &mut BTreeMap<PathBuf, Vec<PathBuf>>) -> Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| CoreError::io(dir, e))?.flatten() {
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| CoreError::io(&path, e))?;
        *count += 1;
        if *count > MAX_ENTRIES {
            return Err(CoreError::Pack("la carpeta tiene demasiados archivos".into()));
        }

        if kind.is_dir() {
            scan(&path, depth + 1, count, out)?;
        } else if kind.is_file() && wanted(&path) {
            out.entry(dir.to_path_buf()).or_default().push(path);
        }
    }
    Ok(())
}

fn assign(files: &[PathBuf], warnings: &mut Vec<String>) -> (Option<String>, BTreeMap<Role, PathBuf>) {
    let mut cursors: Vec<&PathBuf> = files
        .iter()
        .filter(|p| extension(p) != "inf" && !is_manifest(p))
        .collect();
    cursors.sort();
    let valid: Vec<&PathBuf> = cursors
        .into_iter()
        .filter(|p| match format::validate_file(p) {
            Ok(_) => true,
            Err(e) => {
                warnings.push(format!("{}: {e}", stem(p)));
                false
            }
        })
        .collect();
    let by_name = |name: &str| {
        valid.iter().find(|p| {
            p.file_name()
                .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name))
        })
    };

    let mut name = None;
    let mut map = BTreeMap::new();
    let mut claimed = BTreeSet::new();
    for path in files.iter().filter(|p| extension(p) == "inf") {
        let Ok(data) = format::read_limited(path, 1024 * 1024) else {
            continue;
        };
        let scheme = inf::parse(&inf::decode_text(&data));
        name = name.or(scheme.name);
        for (role, file) in scheme.files {
            if let Some(found) = by_name(&file) {
                claimed.insert((*found).clone());
                map.entry(role).or_insert_with(|| (*found).clone());
            }
        }
    }
    for path in &valid {
        if claimed.contains(*path) {
            continue;
        }
        if let Some(role) = Role::guess(&stem(path)) {
            map.entry(role).or_insert_with(|| (*path).clone());
        }
    }

    if map.is_empty() {
        if let [only] = valid.as_slice() {
            map.insert(Role::Normal, (*only).clone());
        }
    }
    (name, map)
}

pub fn install(name: &str, source: &str, files: &BTreeMap<Role, PathBuf>) -> Result<String> {
    let staging = Staging::new()?;
    let dir = staging.0.join("pack");
    paths::ensure_dir(&dir)?;

    let previous = packs::list()?
        .into_iter()
        .find(|p| p.manifest.name == name && p.manifest.source == source);
    let mut manifest = Manifest {
        name: name.to_string(),
        source: source.to_string(),
        folder: previous.as_ref().and_then(|p| p.manifest.folder.clone()),
        favorite: previous.as_ref().is_some_and(|p| p.manifest.favorite),
        files: BTreeMap::new(),
        ..Manifest::default()
    };
    for (role, path) in files {
        let data = format::read_limited(path, MAX_FILE_BYTES)?;
        let ext = match format::validate(&data)? {
            format::Kind::Cur => "cur",
            format::Kind::Ani => "ani",
        };
        let file = format!("{role:?}.{ext}").to_lowercase();
        let out = dir.join(&file);
        fs::write(&out, data).map_err(|e| CoreError::io(&out, e))?;
        manifest.files.insert(*role, file);
    }
    let staged = Pack {
        id: String::new(),
        dir: dir.clone(),
        manifest,
    };
    publish(&staging, staged, previous)
}

/// Importa un paquete completo de RustCursor, con estados, efectos y ajustes.
fn install_full(folder: &Path, source: &str) -> Result<String> {
    let path = folder.join(packs::MANIFEST);
    let text = String::from_utf8(format::read_limited(&path, 1024 * 1024)?)
        .map_err(|_| CoreError::Pack("pack.toml no es texto".into()))?;
    let mut manifest: Manifest = toml::from_str(&text).map_err(|e| CoreError::Pack(e.to_string()))?;
    if manifest.name.trim().is_empty() || manifest.all_files().any(|f| !packs::is_safe_name(f)) {
        return Err(CoreError::Pack("pack.toml no válido".into()));
    }
    let staging = Staging::new()?;
    let dir = staging.0.join("pack");
    paths::ensure_dir(&dir)?;
    for file in manifest.all_files() {
        let data = format::read_limited(&folder.join(file), MAX_FILE_BYTES)?;
        format::validate(&data)?;
        let out = dir.join(file);
        fs::write(&out, data).map_err(|e| CoreError::io(&out, e))?;
    }
    let previous = packs::list()?
        .into_iter()
        .find(|p| p.manifest.name == manifest.name && p.manifest.source == source);
    manifest.source = source.to_string();
    manifest.folder = previous.as_ref().and_then(|p| p.manifest.folder.clone());
    manifest.favorite = previous.as_ref().is_some_and(|p| p.manifest.favorite);
    let staged = Pack {
        id: String::new(),
        dir,
        manifest,
    };
    publish(&staging, staged, previous)
}

fn publish(staging: &Staging, staged: Pack, previous: Option<Pack>) -> Result<String> {
    staged.validate()?;
    staged.save_manifest()?;
    let dir = staged.dir;
    let name = staged.manifest.name.as_str();

    let packs_dir = paths::packs_dir()?;
    let id = match previous {
        Some(old) => {
            let aside = staging.0.join("old");
            fs::rename(&old.dir, &aside).map_err(|e| CoreError::io(&old.dir, e))?;
            if let Err(e) = fs::rename(&dir, &old.dir) {
                let _ = fs::rename(&aside, &old.dir);
                return Err(CoreError::io(&old.dir, e));
            }
            old.id
        }
        None => {
            let id = packs::unique_id(&packs_dir, name);
            let target = packs_dir.join(&id);
            fs::rename(&dir, &target).map_err(|e| CoreError::io(&target, e))?;
            id
        }
    };
    Ok(id)
}

fn import_tree(root: &Path, fallback: &str, source: &str, report: &mut Report) -> Result<()> {
    let mut groups = BTreeMap::new();
    scan(root, 0, &mut 0, &mut groups)?;
    for (dir, files) in groups {
        if files.iter().any(|f| is_manifest(f)) {
            match install_full(&dir, source) {
                Ok(id) => report.installed.push(id),
                Err(e) => report.warnings.push(format!("{}: {e}", stem(&dir))),
            }
            continue;
        }
        let (scheme_name, map) = assign(&files, &mut report.warnings);
        if map.is_empty() {
            continue;
        }
        let folder = dir
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|_| dir != root)
            .unwrap_or(fallback);
        let name = scheme_name.unwrap_or_else(|| folder.trim_end_matches("-Windows").to_string());
        let name = name.trim_end_matches(" Cursors").trim().to_string();
        match install(&name, source, &map) {
            Ok(id) => report.installed.push(id),
            Err(e) => report.warnings.push(format!("{name}: {e}")),
        }
    }
    Ok(())
}

pub fn import(inputs: &[PathBuf], source: &str) -> Result<Report> {
    let mut report = Report::default();
    let mut loose = Vec::new();
    for path in inputs {
        let result = if path.is_dir() {
            import_tree(path, &stem(path), source, &mut report)
        } else {
            match extension(path).as_str() {
                "zip" => Staging::new().and_then(|s| {
                    extract_zip(path, &s.0)?;
                    crate::xcursor::convert_zip(path, &s.0, &stem(path))?;
                    import_tree(&s.0, &stem(path), source, &mut report)
                }),
                "gz" | "tgz" | "xz" | "txz" | "bz2" | "tbz2" => Staging::new().and_then(|s| {
                    crate::xcursor::convert_tar(path, &s.0, &stem(path).replace(".tar", ""))?;
                    import_tree(&s.0, &stem(path), source, &mut report)
                }),
                "inf" => path
                    .parent()
                    .ok_or_else(|| CoreError::Pack("ruta sin carpeta".into()))
                    .and_then(|dir| import_tree(dir, &stem(dir), source, &mut report)),
                "cur" | "ani" => {
                    loose.push(path.clone());
                    Ok(())
                }
                _ => Err(CoreError::Pack("tipo de archivo no admitido".into())),
            }
        };
        if let Err(e) = result {
            report.warnings.push(format!("{}: {e}", path.display()));
        }
    }

    if let Some(first) = loose.first() {
        let (_, map) = assign(&loose, &mut report.warnings);
        if map.is_empty() {
            report
                .warnings
                .push("no se pudo deducir el rol de los cursores sueltos; usa la pestaña Crear".into());
        } else {
            match install(&stem(first), source, &map) {
                Ok(id) => report.installed.push(id),
                Err(e) => report.warnings.push(e.to_string()),
            }
        }
    }
    if report.installed.is_empty() {
        let why = report
            .warnings
            .first()
            .cloned()
            .unwrap_or_else(|| "no se encontraron cursores .cur/.ani".into());
        return Err(CoreError::Pack(why));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_pack_keeps_states_and_effects() -> Result<()> {
        let base = std::env::temp_dir().join(format!("rc-full-{}", std::process::id()));
        let source = base.join("src/p-x");
        paths::ensure_dir(&source)?;
        std::env::set_var("RUSTCURSOR_HOME", base.join("home"));
        let data = format::encode_cur(&format::Bitmap {
            width: 32,
            height: 32,
            hot_x: 0,
            hot_y: 0,
            rgba: vec![255; 32 * 32 * 4],
        })?;
        for f in ["a.cur", "b.cur"] {
            paths::atomic_write(&source.join(f), &data)?;
        }
        let toml = "name = \"X\"\n[files]\nNormal = \"a.cur\"\n[states.Pressed]\nNormal = \"b.cur\"\n[[effects]]\nkind = \"Sparks\"\n";
        paths::atomic_write(&source.join(packs::MANIFEST), toml.as_bytes())?;
        let report = import(&[base.join("src")], "local")?;
        let pack = Pack::load(&report.installed[0])?;
        assert_eq!(pack.manifest.effects.len(), 1);
        assert!(pack
            .manifest
            .state_file(crate::interaction::State::Pressed, Role::Normal)
            .is_some());
        pack.validate()?;
        let _ = fs::remove_dir_all(base);
        Ok(())
    }
}
