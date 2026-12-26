use super::{u16_at, u32_at, MAX_DIMENSION};
use crate::{CoreError, Result};

#[derive(Debug, Clone)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct CurEntry {
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub bpp: u16,
    offset: usize,
    len: usize,
}

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

fn bad(msg: &str) -> CoreError {
    CoreError::Format(msg.into())
}

pub(crate) fn parse_dir(data: &[u8], allow_icon: bool) -> Result<Vec<CurEntry>> {
    let kind = u16_at(data, 2)?;
    if u16_at(data, 0)? != 0 || !(kind == 2 || (allow_icon && kind == 1)) {
        return Err(bad("cabecera ICONDIR incorrecta"));
    }
    let count = usize::from(u16_at(data, 4)?);
    if count == 0 || count > 64 {
        return Err(bad("número de imágenes fuera de rango"));
    }
    let dir_end = 6 + count * 16;
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let len = u32_at(data, base + 8)? as usize;
        let offset = u32_at(data, base + 12)? as usize;
        let end = offset.checked_add(len).ok_or_else(|| bad("desbordamiento"))?;
        if offset < dir_end || end > data.len() || len < 40 {
            return Err(bad("imagen fuera de los límites del archivo"));
        }
        let img = data.get(offset..end).ok_or_else(|| bad("imagen truncada"))?;
        let (width, height, bpp) = if img.starts_with(PNG_MAGIC) {
            let be = |o: usize| -> Result<u32> { Ok(u32_at(img, o)?.swap_bytes()) };
            (be(16)?, be(20)?, 32)
        } else {
            if u32_at(img, 0)? != 40 {
                return Err(bad("BITMAPINFOHEADER no soportado"));
            }
            let w = u32_at(img, 4)?;
            let h = u32_at(img, 8)?;
            let bpp = u16_at(img, 14)?;
            if !matches!(bpp, 1 | 4 | 8 | 24 | 32) || u32_at(img, 16)? != 0 {
                return Err(bad("profundidad o compresión no soportada"));
            }
            (w, h / 2, bpp)
        };
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(bad("dimensiones fuera de rango (1–256)"));
        }
        let (hot_x, hot_y) = if kind == 2 {
            (u32::from(u16_at(data, base + 4)?), u32::from(u16_at(data, base + 6)?))
        } else {
            (0, 0)
        };
        if hot_x >= width || hot_y >= height {
            return Err(bad("hotspot fuera de la imagen"));
        }
        let entry = CurEntry {
            width,
            height,
            hot_x,
            hot_y,
            bpp,
            offset,
            len,
        };
        if !img.starts_with(PNG_MAGIC) {
            dib_layout(&entry, img)?;
        }
        entries.push(entry);
    }
    Ok(entries)
}

pub fn parse_cur(data: &[u8]) -> Result<Vec<CurEntry>> {
    parse_dir(data, false)
}

struct Layout {
    palette: usize,
    xor: usize,
    and: usize,
    xor_stride: usize,
    and_stride: usize,
}

fn dib_layout(e: &CurEntry, img: &[u8]) -> Result<Layout> {
    let (w, h, bpp) = (e.width as usize, e.height as usize, usize::from(e.bpp));
    let used = u32_at(img, 32)? as usize;
    let colors = if bpp <= 8 {
        if used == 0 || used > 1 << bpp {
            1 << bpp
        } else {
            used
        }
    } else {
        0
    };
    let palette = 40;
    let xor = palette + colors * 4;
    let xor_stride = (w * bpp).div_ceil(32) * 4;
    let and_stride = w.div_ceil(32) * 4;
    let and = xor + xor_stride * h;

    let needed = if bpp == 32 { and } else { and + and_stride * h };
    if needed > img.len() {
        return Err(bad("datos de píxeles incompletos"));
    }
    Ok(Layout {
        palette,
        xor,
        and,
        xor_stride,
        and_stride,
    })
}

pub fn decode_best(data: &[u8], target: u32) -> Result<Bitmap> {
    let entries = parse_dir(data, true)?;
    let best = entries
        .iter()
        .min_by_key(|e| (e.width < target, e.width.abs_diff(target), u16::MAX - e.bpp))
        .ok_or_else(|| bad("sin imágenes"))?;
    let img = data
        .get(best.offset..best.offset + best.len)
        .ok_or_else(|| bad("truncado"))?;
    if img.starts_with(PNG_MAGIC) {
        decode_png(best, img)
    } else {
        decode_dib(best, img)
    }
}

#[cfg(feature = "sources")]
fn decode_png(e: &CurEntry, img: &[u8]) -> Result<Bitmap> {
    let decoded = image::load_from_memory_with_format(img, image::ImageFormat::Png)
        .map_err(|err| CoreError::Image(err.to_string()))?
        .to_rgba8();
    if decoded.dimensions() != (e.width, e.height) {
        return Err(bad("PNG incoherente"));
    }
    Ok(Bitmap {
        width: e.width,
        height: e.height,
        hot_x: e.hot_x,
        hot_y: e.hot_y,
        rgba: decoded.into_raw(),
    })
}

#[cfg(not(feature = "sources"))]
fn decode_png(_: &CurEntry, _: &[u8]) -> Result<Bitmap> {
    Err(bad("la decodificación PNG no está incluida en este binario"))
}

fn decode_dib(e: &CurEntry, img: &[u8]) -> Result<Bitmap> {
    let l = dib_layout(e, img)?;
    let (w, h) = (e.width as usize, e.height as usize);
    let byte = |o: usize| img.get(o).copied().unwrap_or(0);
    let mut rgba = vec![0u8; w * h * 4];
    let mut any_alpha = false;
    for y in 0..h {
        let row = l.xor + (h - 1 - y) * l.xor_stride;
        for x in 0..w {
            let (b, g, r, a) = match e.bpp {
                32 => (
                    byte(row + x * 4),
                    byte(row + x * 4 + 1),
                    byte(row + x * 4 + 2),
                    byte(row + x * 4 + 3),
                ),
                24 => (byte(row + x * 3), byte(row + x * 3 + 1), byte(row + x * 3 + 2), 255),
                bpp => {
                    let bpp = usize::from(bpp);
                    let bit = x * bpp;
                    let shift = 8 - bpp - (bit % 8);
                    let idx = usize::from((byte(row + bit / 8) >> shift) & (((1u16 << bpp) - 1) as u8));
                    let p = l.palette + idx * 4;
                    (byte(p), byte(p + 1), byte(p + 2), 255)
                }
            };
            any_alpha |= e.bpp == 32 && a != 0;
            if let Some(px) = rgba.get_mut((y * w + x) * 4..(y * w + x) * 4 + 4) {
                px.copy_from_slice(&[r, g, b, a]);
            }
        }
    }

    if !any_alpha {
        for y in 0..h {
            let row = l.and + (h - 1 - y) * l.and_stride;
            for x in 0..w {
                let transparent = byte(row + x / 8) & (0x80 >> (x % 8)) != 0;
                if let Some(a) = rgba.get_mut((y * w + x) * 4 + 3) {
                    *a = if transparent { 0 } else { 255 };
                }
            }
        }
    }
    Ok(Bitmap {
        width: e.width,
        height: e.height,
        hot_x: e.hot_x,
        hot_y: e.hot_y,
        rgba,
    })
}

pub fn encode_cur(b: &Bitmap) -> Result<Vec<u8>> {
    encode_cur_sizes(std::slice::from_ref(b))
}

pub fn encode_cur_sizes(images: &[Bitmap]) -> Result<Vec<u8>> {
    if images.is_empty() || images.len() > 64 {
        return Err(bad("número de imágenes fuera de rango"));
    }
    let blobs = images.iter().map(dib).collect::<Result<Vec<_>>>()?;
    let mut out = vec![0, 0, 2, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (b, blob) in images.iter().zip(&blobs) {
        out.extend_from_slice(&[(b.width % 256) as u8, (b.height % 256) as u8, 0, 0]);
        out.extend_from_slice(&(b.hot_x as u16).to_le_bytes());
        out.extend_from_slice(&(b.hot_y as u16).to_le_bytes());
        out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += blob.len();
    }
    blobs.iter().for_each(|blob| out.extend_from_slice(blob));
    Ok(out)
}

fn dib(b: &Bitmap) -> Result<Vec<u8>> {
    let (w, h) = (b.width as usize, b.height as usize);
    if w == 0 || h == 0 || b.width > MAX_DIMENSION || b.height > MAX_DIMENSION {
        return Err(bad("dimensiones fuera de rango"));
    }
    if b.hot_x >= b.width || b.hot_y >= b.height || b.rgba.len() != w * h * 4 {
        return Err(bad("hotspot o búfer de píxeles incoherente"));
    }
    let and_stride = w.div_ceil(32) * 4;
    let image_len = 40 + w * h * 4 + and_stride * h;
    let mut out = Vec::with_capacity(image_len);
    for v in [40, b.width, b.height * 2] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for row in b.rgba.chunks_exact(w * 4).rev() {
        for px in row.chunks_exact(4) {
            if let [r, g, bl, a] = *px {
                out.extend_from_slice(&[bl, g, r, a]);
            }
        }
    }
    for row in b.rgba.chunks_exact(w * 4).rev() {
        let mut mask = vec![0u8; and_stride];
        for (x, px) in row.chunks_exact(4).enumerate() {
            if px.get(3) == Some(&0) {
                if let Some(m) = mask.get_mut(x / 8) {
                    *m |= 0x80 >> (x % 8);
                }
            }
        }
        out.extend_from_slice(&mask);
    }
    Ok(out)
}
