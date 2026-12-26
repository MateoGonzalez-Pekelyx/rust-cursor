use super::cur::{decode_best, parse_dir};
use super::{u32_at, Frame};
use crate::{CoreError, Result};

const MAX_FRAMES: usize = 1000;

const MAX_PREVIEW_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub struct Ani<'a> {
    icons: Vec<&'a [u8]>,

    steps: Vec<(usize, u32)>,
}

fn bad(msg: &str) -> CoreError {
    CoreError::Format(format!("ANI: {msg}"))
}

fn chunks(mut data: &[u8]) -> Result<Vec<(&[u8], &[u8])>> {
    let mut out = Vec::new();
    while data.len() >= 8 {
        let id = data.get(..4).ok_or_else(|| bad("truncado"))?;
        let len = u32_at(data, 4)? as usize;
        let end = len.checked_add(8).ok_or_else(|| bad("desbordamiento"))?;
        out.push((id, data.get(8..end).ok_or_else(|| bad("chunk truncado"))?));
        data = data.get(end + (len & 1)..).unwrap_or_default();
        if out.len() > MAX_FRAMES + 16 {
            return Err(bad("demasiados chunks"));
        }
    }
    Ok(out)
}

impl<'a> Ani<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        if super::sniff(data) != Some(super::Kind::Ani) {
            return Err(bad("falta RIFF/ACON"));
        }
        let riff_len = (u32_at(data, 4)? as usize).saturating_add(8).min(data.len());
        let body = data.get(12..riff_len).ok_or_else(|| bad("truncado"))?;
        let (mut anih, mut rate, mut seq, mut icons) = (None, None, None, Vec::new());
        for (id, content) in chunks(body)? {
            match id {
                b"anih" => anih = Some(content),
                b"rate" => rate = Some(content),
                b"seq " => seq = Some(content),
                b"LIST" if content.starts_with(b"fram") => {
                    for (sub, icon) in chunks(content.get(4..).unwrap_or_default())? {
                        if sub == b"icon" {
                            parse_dir(icon, true)?;
                            icons.push(icon);
                        }
                    }
                }
                _ => {}
            }
        }
        let anih = anih.ok_or_else(|| bad("falta anih"))?;
        if anih.len() < 36 {
            return Err(bad("anih demasiado corto"));
        }
        let n_frames = u32_at(anih, 4)? as usize;
        let n_steps = u32_at(anih, 8)? as usize;
        let jif = u32_at(anih, 28)?.max(1);
        if u32_at(anih, 32)? & 1 == 0 {
            return Err(bad("fotogramas sin formato de icono"));
        }
        if n_frames == 0 || n_frames > MAX_FRAMES || n_steps > MAX_FRAMES || icons.len() != n_frames {
            return Err(bad("recuento de fotogramas incoherente"));
        }
        let count = if n_steps == 0 { n_frames } else { n_steps };
        let mut steps = Vec::with_capacity(count);
        for i in 0..count {
            let frame = match seq {
                Some(s) => u32_at(s, i * 4)? as usize,
                None => i,
            };
            if frame >= n_frames {
                return Err(bad("secuencia fuera de rango"));
            }
            let ticks = match rate {
                Some(r) => u32_at(r, i * 4)?,
                None => jif,
            };
            steps.push((frame, ticks.clamp(1, 60 * 60)));
        }
        Ok(Self { icons, steps })
    }

    pub fn decode(&self, target: u32) -> Result<Vec<Frame>> {
        let mut used = 0;
        let mut frames = Vec::new();
        for &(index, ticks) in &self.steps {
            let icon = self.icons.get(index).ok_or_else(|| bad("índice"))?;
            let bitmap = decode_best(icon, target)?;
            used += bitmap.rgba.len();
            if used > MAX_PREVIEW_BYTES {
                break;
            }
            frames.push(Frame {
                bitmap,
                delay_ms: ticks * 1000 / 60,
            });
        }
        Ok(frames)
    }
}

pub fn encode_ani(frames: &[(Vec<u8>, u32)]) -> Result<Vec<u8>> {
    if frames.is_empty() || frames.len() > MAX_FRAMES {
        return Err(bad("número de fotogramas fuera de rango"));
    }
    fn chunk(out: &mut Vec<u8>, id: &[u8; 4], content: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(content);
        if content.len() % 2 == 1 {
            out.push(0);
        }
    }
    let n = frames.len() as u32;
    let default_rate = frames.first().map_or(6, |f| f.1.max(1));
    let anih: Vec<u8> = [36, n, n, 0, 0, 0, 0, default_rate, 1]
        .iter()
        .flat_map(|v: &u32| v.to_le_bytes())
        .collect();
    let rate: Vec<u8> = frames.iter().flat_map(|f| f.1.max(1).to_le_bytes()).collect();
    let mut list = b"fram".to_vec();
    for (cur, _) in frames {
        parse_dir(cur, false)?;
        chunk(&mut list, b"icon", cur);
    }
    let mut body = b"ACON".to_vec();
    chunk(&mut body, b"anih", &anih);
    chunk(&mut body, b"rate", &rate);
    chunk(&mut body, b"LIST", &list);
    let mut out = Vec::with_capacity(body.len() + 8);
    chunk(&mut out, b"RIFF", &body);
    Ok(out)
}
