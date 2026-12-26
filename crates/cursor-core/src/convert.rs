use crate::format::{encode_ani, encode_cur, Bitmap};
use crate::{CoreError, Result};
use image::codecs::gif::GifDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

const MAX_SOURCE_SIDE: u32 = 2048;
const MAX_SOURCE_FRAMES: usize = 256;
const MAX_SOURCE_BYTES: usize = 256 * 1024 * 1024;

pub struct SourceFrame {
    pub image: RgbaImage,
    pub delay_ms: u32,
}

fn ierr(e: impl std::fmt::Display) -> CoreError {
    CoreError::Image(e.to_string())
}

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(MAX_SOURCE_SIDE);
    l.max_image_height = Some(MAX_SOURCE_SIDE);
    l.max_alloc = Some(MAX_SOURCE_BYTES as u64);
    l
}

pub fn load(path: &Path) -> Result<Vec<SourceFrame>> {
    let open = || File::open(path).map(BufReader::new).map_err(|e| CoreError::io(path, e));
    let mut reader = ImageReader::new(open()?)
        .with_guessed_format()
        .map_err(|e| CoreError::io(path, e))?;
    reader.limits(limits());
    match reader.format() {
        Some(ImageFormat::Png) => Ok(vec![SourceFrame {
            image: reader.decode().map_err(ierr)?.to_rgba8(),
            delay_ms: 0,
        }]),
        Some(ImageFormat::Gif) => {
            let mut decoder = GifDecoder::new(open()?).map_err(ierr)?;
            decoder.set_limits(limits()).map_err(ierr)?;
            let mut frames = Vec::new();
            let mut bytes = 0;
            for frame in decoder.into_frames() {
                let frame = frame.map_err(ierr)?;
                let (num, den) = frame.delay().numer_denom_ms();
                let delay = num / den.max(1);
                let image = frame.into_buffer();
                bytes += image.as_raw().len();
                if frames.len() >= MAX_SOURCE_FRAMES || bytes > MAX_SOURCE_BYTES {
                    return Err(CoreError::Image("el GIF tiene demasiados fotogramas".into()));
                }

                frames.push(SourceFrame {
                    image,
                    delay_ms: if delay < 20 { 100 } else { delay },
                });
            }
            if frames.is_empty() {
                return Err(CoreError::Image("GIF vacío".into()));
            }
            Ok(frames)
        }
        _ => Err(CoreError::Image("solo se admiten PNG y GIF".into())),
    }
}

pub fn render(source: &RgbaImage, size: u32, hot: (u32, u32)) -> Bitmap {
    let size = size.clamp(16, 256);
    let (w, h) = source.dimensions();
    let longest = w.max(h).max(1);
    let nw = (w * size / longest).clamp(1, size);
    let nh = (h * size / longest).clamp(1, size);

    let mut pre = source.clone();
    for p in pre.pixels_mut() {
        let a = u16::from(p.0[3]);
        for c in p.0.iter_mut().take(3) {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    let mut small = imageops::resize(&pre, nw, nh, FilterType::CatmullRom);
    for p in small.pixels_mut() {
        let a = u16::from(p.0[3]);
        for c in p.0.iter_mut().take(3) {
            *c = (u16::from(*c) * 255).checked_div(a).map_or(0, |v| v.min(255) as u8);
        }
    }
    let mut canvas = RgbaImage::new(size, size);
    imageops::replace(
        &mut canvas,
        &small,
        i64::from((size - nw) / 2),
        i64::from((size - nh) / 2),
    );
    Bitmap {
        width: size,
        height: size,
        hot_x: hot.0.min(size - 1),
        hot_y: hot.1.min(size - 1),
        rgba: canvas.into_raw(),
    }
}

pub fn export(frames: &[SourceFrame], size: u32, hot: (u32, u32)) -> Result<(&'static str, Vec<u8>)> {
    match frames {
        [] => Err(CoreError::Image("sin fotogramas".into())),
        [one] => Ok(("cur", encode_cur(&render(&one.image, size, hot))?)),
        many => {
            let encoded = many
                .iter()
                .map(|f| {
                    let jiffies = (f.delay_ms * 60 + 500) / 1000;
                    Ok((encode_cur(&render(&f.image, size, hot))?, jiffies.max(1)))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(("ani", encode_ani(&encoded)?))
        }
    }
}
