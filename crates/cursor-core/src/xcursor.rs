use crate::format::{encode_ani, encode_cur_sizes, Bitmap};
use crate::{CoreError, Result, Role};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path};

const MAX_ARCHIVE: u64 = 500 * 1024 * 1024;
const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_KEPT: u64 = 300 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
const MAX_THEMES: usize = 24;
const MAX_FRAMES: usize = 120;

const SIZES: [u32; 3] = [32, 48, 64];
const IMAGE_CHUNK: u32 = 0xfffd_0002;

const NAMES: [(Role, &[&str]); 13] = [
    (Role::Normal, &["left_ptr", "default", "arrow", "top_left_arrow"]),
    (Role::IBeam, &["xterm", "text", "ibeam"]),
    (Role::Wait, &["watch", "wait"]),
    (Role::Cross, &["crosshair", "cross", "tcross"]),
    (Role::Up, &["up_arrow", "up-arrow", "center_ptr", "sb_up_arrow"]),
    (
        Role::SizeNwse,
        &["size_fdiag", "nwse-resize", "bd_double_arrow", "top_left_corner"],
    ),
    (
        Role::SizeNesw,
        &["size_bdiag", "nesw-resize", "fd_double_arrow", "top_right_corner"],
    ),
    (
        Role::SizeWe,
        &[
            "sb_h_double_arrow",
            "ew-resize",
            "size_hor",
            "h_double_arrow",
            "col-resize",
        ],
    ),
    (
        Role::SizeNs,
        &[
            "sb_v_double_arrow",
            "ns-resize",
            "size_ver",
            "v_double_arrow",
            "row-resize",
        ],
    ),
    (Role::SizeAll, &["fleur", "size_all", "all-scroll", "move"]),
    (
        Role::No,
        &["not-allowed", "crossed_circle", "forbidden", "no-drop", "circle"],
    ),
    (Role::Hand, &["hand2", "pointer", "pointing_hand", "hand1", "hand"]),
    (Role::AppStarting, &["left_ptr_watch", "progress", "half-busy"]),
];

fn bad(msg: &str) -> CoreError {
    CoreError::Format(format!("XCursor: {msg}"))
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32> {
    data.get(offset..offset.saturating_add(4))
        .and_then(|s| s.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or_else(|| bad("archivo truncado"))
}

fn image_at(data: &[u8], pos: usize) -> Result<(Bitmap, u32)> {
    let field = |i: usize| u32_at(data, pos + i * 4);
    let (header, kind) = (field(0)? as usize, field(1)?);
    let (width, height) = (field(4)?, field(5)?);
    if kind != IMAGE_CHUNK || header < 36 || width == 0 || height == 0 || width > 256 || height > 256 {
        return Err(bad("imagen no válida"));
    }
    let start = pos.checked_add(header).ok_or_else(|| bad("desbordamiento"))?;
    let len = (width * height * 4) as usize;
    let pixels = data
        .get(start..start.saturating_add(len))
        .ok_or_else(|| bad("píxeles incompletos"))?;
    let mut rgba = Vec::with_capacity(len);
    for px in pixels.chunks_exact(4) {
        if let [b, g, r, a] = *px {
            let straight = |c: u8| {
                (u16::from(c) * 255)
                    .checked_div(u16::from(a))
                    .map_or(0, |v| v.min(255) as u8)
            };
            rgba.extend_from_slice(&[straight(r), straight(g), straight(b), a]);
        }
    }
    let bitmap = Bitmap {
        width,
        height,
        hot_x: field(6)?.min(width - 1),
        hot_y: field(7)?.min(height - 1),
        rgba,
    };
    Ok((bitmap, field(8)?))
}

pub fn convert(data: &[u8]) -> Result<(&'static str, Vec<u8>)> {
    if !data.starts_with(b"Xcur") {
        return Err(bad("falta la firma"));
    }
    let header = u32_at(data, 4)? as usize;
    let count = u32_at(data, 12)? as usize;
    if count > 4096 {
        return Err(bad("índice demasiado grande"));
    }
    let mut by_size: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for i in 0..count {
        let entry = header.saturating_add(i * 12);
        if u32_at(data, entry)? == IMAGE_CHUNK {
            by_size
                .entry(u32_at(data, entry + 4)?)
                .or_default()
                .push(u32_at(data, entry + 8)? as usize);
        }
    }

    let mut chosen: Vec<u32> = SIZES
        .iter()
        .filter_map(|want| by_size.keys().copied().min_by_key(|k| (*k < *want, k.abs_diff(*want))))
        .collect();
    chosen.sort_unstable();
    chosen.dedup();
    let frames = chosen
        .first()
        .and_then(|s| by_size.get(s))
        .map_or(0, Vec::len)
        .min(MAX_FRAMES);
    if frames == 0 {
        return Err(bad("sin imágenes"));
    }
    let mut out = Vec::with_capacity(frames);
    for i in 0..frames {
        let mut images: Vec<Bitmap> = Vec::new();
        let mut delay = 0;
        for size in &chosen {
            let Some(&pos) = by_size.get(size).and_then(|v| v.get(i)) else {
                continue;
            };
            let (bitmap, ms) = image_at(data, pos)?;
            delay = ms;
            if !images
                .iter()
                .any(|b| b.width == bitmap.width && b.height == bitmap.height)
            {
                images.push(bitmap);
            }
        }
        out.push((
            encode_cur_sizes(&images)?,
            ((delay.min(60_000) * 60 + 500) / 1000).max(1),
        ));
    }
    match out.as_slice() {
        [(one, _)] => Ok(("cur", one.clone())),
        _ => Ok(("ani", encode_ani(&out)?)),
    }
}

#[derive(Default)]
struct Themes {
    files: HashMap<String, HashMap<String, Vec<u8>>>,
    links: HashMap<String, HashMap<String, String>>,
    kept: u64,
}

impl Themes {
    fn locate(path: &Path, fallback: &str) -> Option<(String, String)> {
        let parts: Vec<&str> = path
            .components()
            .filter_map(|c| match c {
                Component::Normal(p) => p.to_str(),
                _ => None,
            })
            .collect();
        match parts.as_slice() {
            [.., theme, dir, name] if *dir == "cursors" => Some(((*theme).to_string(), (*name).to_string())),
            [dir, name] if *dir == "cursors" => Some((fallback.to_string(), (*name).to_string())),
            _ => None,
        }
    }

    fn add_file(&mut self, theme: String, name: String, data: Vec<u8>) -> Result<()> {
        if !data.starts_with(b"Xcur") {
            return Ok(());
        }
        self.kept += data.len() as u64;
        if self.kept > MAX_KEPT {
            return Err(bad("el tema ocupa demasiado"));
        }
        self.files.entry(theme).or_default().insert(name, data);
        Ok(())
    }

    fn resolve(&self, theme: &str, name: &str) -> Option<&Vec<u8>> {
        let mut current = name;
        for _ in 0..8 {
            if let Some(data) = self.files.get(theme).and_then(|f| f.get(current)) {
                return Some(data);
            }
            let target = self.links.get(theme)?.get(current)?;
            current = target.rsplit('/').next().unwrap_or(target);
        }
        None
    }

    fn write(&self, dest: &Path) -> Result<()> {
        let mut names: Vec<&String> = self.files.keys().collect();
        names.sort();
        for theme in names.into_iter().take(MAX_THEMES) {
            if !crate::packs::is_safe_name(theme) {
                continue;
            }
            for (role, aliases) in NAMES {
                let converted = aliases
                    .iter()
                    .filter_map(|a| self.resolve(theme, a))
                    .find_map(|d| convert(d).ok());
                if let Some((ext, bytes)) = converted {
                    let dir = dest.join(theme);
                    crate::paths::ensure_dir(&dir)?;
                    let file = dir.join(format!("{role:?}.{ext}").to_lowercase());
                    fs::write(&file, bytes).map_err(|e| CoreError::io(&file, e))?;
                }
            }
        }
        Ok(())
    }
}

struct Limited<W>(W, u64);

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.1 = self
            .1
            .checked_sub(buf.len() as u64)
            .ok_or_else(|| std::io::Error::other("archivo demasiado grande"))?;
        self.0.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

fn decompress(archive: &Path, tar: &Path) -> Result<()> {
    let io = |e: std::io::Error| CoreError::io(archive, e);
    let mut magic = [0u8; 3];
    fs::File::open(archive)
        .map_err(io)?
        .read_exact(&mut magic)
        .map_err(io)?;
    let mut input = std::io::BufReader::new(fs::File::open(archive).map_err(io)?);
    let mut out = Limited(fs::File::create(tar).map_err(|e| CoreError::io(tar, e))?, MAX_ARCHIVE);
    match magic {
        [0x1f, 0x8b, _] => {
            std::io::copy(&mut flate2::read::GzDecoder::new(input), &mut out).map_err(io)?;
        }
        [b'B', b'Z', b'h'] => {
            std::io::copy(&mut bzip2::read::BzDecoder::new(input), &mut out).map_err(io)?;
        }
        [0xfd, b'7', b'z'] => {
            lzma_rs::xz_decompress(&mut input, &mut out).map_err(|e| CoreError::Pack(format!("XZ: {e:?}")))?
        }
        _ => return Err(CoreError::Pack("compresión no admitida".into())),
    }
    Ok(())
}

pub fn convert_tar(archive: &Path, dest: &Path, fallback: &str) -> Result<()> {
    let tar_path = dest.with_extension("tar");
    let result = decompress(archive, &tar_path).and_then(|()| read_tar(&tar_path, dest, fallback));
    let _ = fs::remove_file(&tar_path);
    result
}

fn read_tar(tar_path: &Path, dest: &Path, fallback: &str) -> Result<()> {
    let io = |e: std::io::Error| CoreError::io(tar_path, e);
    let mut tar = tar::Archive::new(fs::File::open(tar_path).map_err(io)?);
    let mut themes = Themes::default();
    let mut windows = 0u64;
    for (count, entry) in tar.entries().map_err(io)?.enumerate() {
        if count >= MAX_ENTRIES {
            return Err(CoreError::Pack("demasiados archivos".into()));
        }
        let mut entry = entry.map_err(io)?;
        let path = entry.path().map_err(io)?.into_owned();

        if !path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        {
            continue;
        }
        let kind = entry.header().entry_type();
        let location = Themes::locate(&path, fallback);
        if kind.is_symlink() || kind.is_hard_link() {
            let target = entry.link_name().map_err(io)?.map(|t| t.to_string_lossy().into_owned());
            if let (Some((theme, name)), Some(target)) = (location, target) {
                themes.links.entry(theme).or_default().insert(name, target);
            }
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_windows = matches!(ext.as_str(), "cur" | "ani" | "inf");
        if !kind.is_file() || (location.is_none() && !is_windows) || entry.size() > MAX_FILE {
            continue;
        }
        let mut data = Vec::new();
        (&mut entry).take(MAX_FILE).read_to_end(&mut data).map_err(io)?;
        if is_windows {
            windows += data.len() as u64;
            if windows > MAX_KEPT {
                return Err(CoreError::Pack("el paquete ocupa demasiado".into()));
            }
            let out = dest.join(&path);
            if let Some(parent) = out.parent() {
                crate::paths::ensure_dir(parent)?;
            }
            fs::write(&out, data).map_err(|e| CoreError::io(&out, e))?;
        } else if let Some((theme, name)) = location {
            themes.add_file(theme, name, data)?;
        }
    }
    themes.write(dest)
}

pub fn convert_zip(archive: &Path, dest: &Path, fallback: &str) -> Result<()> {
    let zerr = |e: zip::result::ZipError| CoreError::Pack(format!("ZIP: {e}"));
    let file = fs::File::open(archive).map_err(|e| CoreError::io(archive, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(zerr)?;
    let mut themes = Themes::default();
    for i in 0..zip.len().min(MAX_ENTRIES) {
        let mut entry = zip.by_index(i).map_err(zerr)?;
        let Some((theme, name)) = entry.enclosed_name().and_then(|p| Themes::locate(&p, fallback)) else {
            continue;
        };
        if entry.is_dir() || entry.size() > MAX_FILE {
            continue;
        }
        let link = entry.is_symlink();
        let mut data = Vec::new();
        (&mut entry)
            .take(MAX_FILE)
            .read_to_end(&mut data)
            .map_err(|e| CoreError::io(archive, e))?;
        if link {
            themes
                .links
                .entry(theme)
                .or_default()
                .insert(name, String::from_utf8_lossy(&data).into_owned());
        } else {
            themes.add_file(theme, name, data)?;
        }
    }
    themes.write(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut d = b"Xcur".to_vec();
        let push = |d: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|x| d.extend_from_slice(&x.to_le_bytes()));
        push(&mut d, &[16, 0x10000, 2]);
        push(&mut d, &[IMAGE_CHUNK, 32, 40, IMAGE_CHUNK, 32, 92]);
        for _ in 0..2 {
            push(&mut d, &[36, IMAGE_CHUNK, 32, 1, 2, 2, 1, 1, 100]);
            push(&mut d, &[0xff00_00ff; 4]);
        }
        d
    }

    #[test]
    fn animated_to_ani() -> Result<()> {
        let (ext, bytes) = convert(&sample())?;
        assert_eq!(ext, "ani");
        let frames = crate::format::load_frames(&bytes, 32)?;
        assert_eq!(frames.len(), 2);
        assert_eq!(
            frames.first().map(|f| f.bitmap.rgba.get(..4)),
            Some(Some([0, 0, 255, 255].as_slice()))
        );
        Ok(())
    }

    #[test]
    fn corrupt_never_panics() {
        let data = sample();
        for i in 4..data.len() {
            for v in [0, 1, 0x7f, 0xff] {
                let mut d = data.clone();
                if let Some(b) = d.get_mut(i) {
                    *b = v;
                }
                let _ = convert(&d);
                let _ = convert(data.get(..i).unwrap_or_default());
            }
        }
    }
}
