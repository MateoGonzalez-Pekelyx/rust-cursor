use crate::{paths, CoreError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CACHE_TTL_SECS: u64 = 3600;
const MAX_JSON: u64 = 8 * 1024 * 1024;

fn net(e: impl std::fmt::Display) -> CoreError {
    CoreError::Network(e.to_string())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent(concat!("RustCursor/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn read_body(body: &mut ureq::Body, max: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    body.as_reader().take(max + 1).read_to_end(&mut data).map_err(net)?;
    if data.len() as u64 > max {
        return Err(CoreError::Network("respuesta demasiado grande".into()));
    }
    Ok(data)
}

pub fn get_bytes(url: &str, max: u64) -> Result<Vec<u8>> {
    let mut res = agent().get(url).call().map_err(net)?;
    if !res.status().is_success() {
        return Err(CoreError::Network(format!("HTTP {} en {url}", res.status().as_u16())));
    }
    read_body(res.body_mut(), max)
}

#[derive(Serialize, Deserialize, Default)]
struct Cached {
    fetched: u64,
    etag: Option<String>,
    body: String,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn get_cached(url: &str) -> Result<String> {
    let dir = paths::cache_dir()?;
    let key: String = Sha256::digest(url.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = dir.join(format!("{key}.json"));
    let cached: Option<Cached> = std::fs::read(&file).ok().and_then(|d| serde_json::from_slice(&d).ok());
    if let Some(c) = cached
        .as_ref()
        .filter(|c| now().saturating_sub(c.fetched) < CACHE_TTL_SECS)
    {
        return Ok(c.body.clone());
    }
    let api = url.starts_with("https://api.github.com/");
    let search = url.starts_with("https://api.github.com/search/");
    let limit_file = dir.join(if search { "ratelimit-search" } else { "ratelimit-core" });
    let stale = |error: CoreError| cached.as_ref().map(|c| c.body.clone()).ok_or(error);
    if api {
        let reset: u64 = std::fs::read_to_string(&limit_file)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        if reset > now() {
            let mins = (reset - now()).div_ceil(60);
            return stale(CoreError::Network(format!(
                "límite de la API de GitHub alcanzado; reintenta en {mins} min"
            )));
        }
    }
    let mut req = agent().get(url);
    if api {
        req = req.header("Accept", "application/vnd.github+json");
    }
    if let Some(tag) = cached.as_ref().and_then(|c| c.etag.as_deref()) {
        req = req.header("If-None-Match", tag);
    }
    let mut res = match req.call() {
        Ok(r) => r,
        Err(e) => return stale(net(e)),
    };
    let header = |name: &str| {
        res.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let etag = header("etag");
    if api && header("x-ratelimit-remaining").as_deref() == Some("0") {
        if let Some(reset) = header("x-ratelimit-reset") {
            let _ = paths::atomic_write(&limit_file, reset.as_bytes());
        }
    }
    let status = res.status().as_u16();
    let entry = match status {
        304 => Cached {
            fetched: now(),
            etag,
            body: cached.as_ref().map(|c| c.body.clone()).unwrap_or_default(),
        },
        200 => {
            let data = read_body(res.body_mut(), MAX_JSON)?;
            Cached {
                fetched: now(),
                etag,
                body: String::from_utf8(data).map_err(net)?,
            }
        }
        403 | 429 => return stale(CoreError::Network("GitHub rechazó la petición (límite de uso)".into())),
        404 => return Err(CoreError::Network("HTTP 404".into())),
        s => return stale(CoreError::Network(format!("HTTP {s}"))),
    };
    if let Ok(bytes) = serde_json::to_vec(&entry) {
        let _ = paths::atomic_write(&file, &bytes);
    }
    Ok(entry.body)
}
