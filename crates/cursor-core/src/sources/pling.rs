use super::{http, Download};
use crate::{paths, CoreError, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Cursor;

const API: &str = "https://api.pling.com/ocs/v1/content/data";

const CATEGORY: u32 = 107;
pub const PAGE_SIZE: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Sort {
    #[default]
    Popular,
    Rated,
    Newest,
}

impl Sort {
    pub const ALL: [(Sort, &'static str); 3] = [
        (Sort::Popular, "Más descargados"),
        (Sort::Rated, "Mejor valorados"),
        (Sort::Newest, "Novedades"),
    ];

    fn key(self) -> &'static str {
        match self {
            Sort::Popular => "down",
            Sort::Rated => "high",
            Sort::Newest => "new",
        }
    }
}

#[derive(Debug, Clone)]
pub struct GalleryItem {
    pub id: String,
    pub name: String,
    pub author: String,
    pub downloads: u64,
    pub preview: Option<String>,
    pub page: String,
}

#[derive(Debug, Default)]
pub struct Gallery {
    pub items: Vec<GalleryItem>,
    pub total: u64,
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn number(v: &Value, key: &str) -> u64 {
    text(v, key).parse().unwrap_or(0)
}

fn envelope(body: &str) -> Result<Value> {
    let root: Value = serde_json::from_str(body).map_err(|e| CoreError::Network(format!("Pling: {e}")))?;
    if text(&root, "status") != "ok" {
        return Err(CoreError::Network(format!("Pling: {}", text(&root, "message"))));
    }
    Ok(root)
}

fn parse_list(body: &str) -> Result<Gallery> {
    let root = envelope(body)?;
    let items = root
        .get("data")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|v| GalleryItem {
                    id: text(v, "id"),
                    name: text(v, "name"),
                    author: text(v, "personid"),
                    downloads: number(v, "downloads"),
                    preview: ["smallpreviewpic1", "previewpic1"]
                        .iter()
                        .map(|k| text(v, k))
                        .find(|u| u.starts_with("https://")),
                    page: text(v, "detailpage"),
                })
                .filter(|i| !i.id.is_empty() && i.id.chars().all(|c| c.is_ascii_digit()) && !i.name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Ok(Gallery {
        items,
        total: number(&root, "totalitems"),
    })
}

fn supported(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        ".zip", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".cur", ".ani",
    ]
    .iter()
    .any(|e| n.ends_with(e))
}

fn parse_downloads(body: &str) -> Result<Vec<Download>> {
    let root = envelope(body)?;
    let item = root
        .get("data")
        .and_then(|d| d.get(0).or(Some(d)))
        .ok_or_else(|| CoreError::Network("sin datos".into()))?;
    let list: Vec<Download> = (1..=60)
        .filter_map(|i| {
            let url = text(item, &format!("downloadlink{i}"));
            let label = text(item, &format!("downloadname{i}"));
            let free = number(item, &format!("downloadprice{i}")) == 0;
            (free && url.starts_with("https://") && supported(&label)).then_some(Download {
                label,
                url,
                sha256: None,
            })
        })
        .collect();
    if list.is_empty() {
        return Err(CoreError::Network("este tema no ofrece archivos compatibles".into()));
    }
    Ok(list)
}

impl Gallery {
    pub fn fetch(query: &str, sort: Sort, page: u32) -> Result<Gallery> {
        let q: String = query
            .trim()
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let url = format!(
            "{API}?categories={CATEGORY}&search={q}&sortmode={}&page={page}&pagesize={PAGE_SIZE}&format=json",
            sort.key()
        );
        parse_list(&http::get_cached(&url)?)
    }

    pub fn downloads(id: &str) -> Result<Vec<Download>> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err(CoreError::Network("identificador no válido".into()));
        }
        let body = http::get_bytes(&format!("{API}/{id}?format=json"), 4 * 1024 * 1024)?;
        parse_downloads(&String::from_utf8_lossy(&body))
    }
}

pub fn fetch_image(url: &str) -> Result<Vec<crate::format::Frame>> {
    let key: String = Sha256::digest(url.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = paths::cache_dir()?.join(format!("{key}.img"));
    let data = match std::fs::read(&file) {
        Ok(d) => d,
        Err(_) => {
            let d = http::get_bytes(url, 8 * 1024 * 1024)?;
            let _ = paths::atomic_write(&file, &d);
            d
        }
    };
    decode_preview(&data)
}

fn decode_preview(data: &[u8]) -> Result<Vec<crate::format::Frame>> {
    use image::{AnimationDecoder, ImageDecoder, ImageReader, Limits};
    let err = |e: image::ImageError| CoreError::Image(e.to_string());
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    let shrink = |img: image::DynamicImage, delay_ms: u32| {
        let small = img.thumbnail(280, 170).to_rgba8();
        let (width, height) = small.dimensions();
        let bitmap = crate::format::Bitmap {
            width,
            height,
            hot_x: 0,
            hot_y: 0,
            rgba: small.into_raw(),
        };
        crate::format::Frame { bitmap, delay_ms }
    };
    if data.starts_with(b"GIF8") {
        let mut decoder = image::codecs::gif::GifDecoder::new(Cursor::new(data)).map_err(err)?;
        decoder.set_limits(limits).map_err(err)?;
        let mut frames = Vec::new();

        for frame in decoder.into_frames().take(40) {
            let frame = frame.map_err(err)?;
            let (num, den) = frame.delay().numer_denom_ms();
            let delay = (num / den.max(1)).max(40);
            frames.push(shrink(image::DynamicImage::ImageRgba8(frame.into_buffer()), delay));
        }
        return Ok(frames);
    }
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| CoreError::Image(e.to_string()))?;
    reader.limits(limits);
    Ok(vec![shrink(reader.decode().map_err(err)?, 0)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ocs_responses() -> Result<()> {
        let list = parse_list(
            r#"{"status":"ok","totalitems":"2","data":[{"id":42,"name":"Neon","personid":"ana","downloads":"7","previewpic1":"https://x/p.gif"}]}"#,
        )?;
        assert_eq!((list.total, list.items.len()), (2, 1));
        let files = parse_downloads(
            r#"{"status":"ok","data":[{"downloadlink1":"https://x/a.deb","downloadname1":"a.deb","downloadlink2":"https://x/a.tar.xz","downloadname2":"a.tar.xz"}]}"#,
        )?;
        assert_eq!(files.len(), 1);
        Ok(())
    }
}
