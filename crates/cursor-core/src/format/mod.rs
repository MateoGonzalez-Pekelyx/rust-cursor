mod ani;
mod cur;

pub use ani::{encode_ani, Ani};
pub use cur::{decode_best, encode_cur, encode_cur_sizes, parse_cur, Bitmap, CurEntry};

use crate::{CoreError, Result};
use std::io::Read;
use std::path::Path;

pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_DIMENSION: u32 = 256;

#[derive(Debug, Clone)]
pub struct Frame {
    pub bitmap: Bitmap,
    pub delay_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cur,
    Ani,
}

pub fn sniff(data: &[u8]) -> Option<Kind> {
    if data.starts_with(&[0, 0, 2, 0]) {
        Some(Kind::Cur)
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"ACON".as_slice()) {
        Some(Kind::Ani)
    } else {
        None
    }
}

pub fn validate(data: &[u8]) -> Result<Kind> {
    match sniff(data) {
        Some(Kind::Cur) => parse_cur(data).map(|_| Kind::Cur),
        Some(Kind::Ani) => Ani::parse(data).map(|_| Kind::Ani),
        None => Err(CoreError::Format("no es un .cur ni un .ani".into())),
    }
}

pub fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(|e| CoreError::io(path, e))?;
    let mut data = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut data)
        .map_err(|e| CoreError::io(path, e))?;
    if data.len() as u64 > max {
        return Err(CoreError::Format(format!(
            "{} supera {} MB",
            path.display(),
            max / 1024 / 1024
        )));
    }
    Ok(data)
}

pub fn validate_file(path: &Path) -> Result<Kind> {
    validate(&read_limited(path, MAX_FILE_BYTES)?)
}

pub fn load_frames(data: &[u8], target: u32) -> Result<Vec<Frame>> {
    match sniff(data) {
        Some(Kind::Cur) => Ok(vec![Frame {
            bitmap: decode_best(data, target)?,
            delay_ms: 0,
        }]),
        Some(Kind::Ani) => Ani::parse(data)?.decode(target),
        None => Err(CoreError::Format("formato desconocido".into())),
    }
}

pub(crate) fn u16_at(d: &[u8], o: usize) -> Result<u16> {
    d.get(o..o.saturating_add(2))
        .and_then(|s| s.try_into().ok())
        .map(u16::from_le_bytes)
        .ok_or_else(|| CoreError::Format("archivo truncado".into()))
}

pub(crate) fn u32_at(d: &[u8], o: usize) -> Result<u32> {
    d.get(o..o.saturating_add(4))
        .and_then(|s| s.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or_else(|| CoreError::Format("archivo truncado".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Bitmap {
        let rgba = (0..32 * 32).flat_map(|i| [(i % 251) as u8, 10, 20, 255]).collect();
        Bitmap {
            width: 32,
            height: 32,
            hot_x: 3,
            hot_y: 4,
            rgba,
        }
    }

    #[test]
    fn cur_roundtrip() -> Result<()> {
        let bytes = encode_cur(&sample())?;
        assert_eq!(validate(&bytes)?, Kind::Cur);
        let back = decode_best(&bytes, 32)?;
        assert_eq!((back.width, back.hot_x, back.hot_y), (32, 3, 4));
        assert_eq!(back.rgba, sample().rgba);
        Ok(())
    }

    #[test]
    fn ani_roundtrip() -> Result<()> {
        let cur = encode_cur(&sample())?;
        let bytes = encode_ani(&[(cur.clone(), 6), (cur, 12)])?;
        let frames = load_frames(&bytes, 32)?;
        assert_eq!(frames.len(), 2);
        assert_eq!(frames.iter().map(|f| f.delay_ms).collect::<Vec<_>>(), vec![100, 200]);
        Ok(())
    }

    #[test]
    fn corrupt_input_never_panics() -> Result<()> {
        let cur = encode_cur(&sample())?;
        for data in [cur.clone(), encode_ani(&[(cur, 6)])?] {
            for n in (0..data.len()).step_by(7) {
                let _ = load_frames(data.get(..n).unwrap_or_default(), 32);
            }
            for i in 0..data.len().min(200) {
                for v in [0u8, 1, 0x7f, 0x80, 0xff] {
                    let mut d = data.clone();
                    if let Some(b) = d.get_mut(i) {
                        *b = v;
                    }
                    let _ = load_frames(&d, 32);
                }
            }
        }
        Ok(())
    }
}
