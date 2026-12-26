mod catalog;
mod github;
mod http;
mod pling;

pub use catalog::CatalogSource;
pub use github::GitHubSource;
pub use pling::{fetch_image, Gallery, GalleryItem, Sort, PAGE_SIZE};

use crate::importer::{self, Report, Staging};
use crate::{CoreError, Result};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct RemotePack {
    pub name: String,
    pub description: String,
    pub author: String,
    pub license: String,

    pub key: String,
}

#[derive(Debug, Clone)]
pub struct Download {
    pub label: String,
    pub url: String,
    pub sha256: Option<String>,
}

pub trait CursorSource: Send + Sync {
    fn name(&self) -> String;
    fn search(&self, query: &str) -> Result<Vec<RemotePack>>;

    fn downloads(&self, pack: &RemotePack) -> Result<Vec<Download>>;
}

pub fn install(download: &Download, source: &str) -> Result<Report> {
    let data = http::get_bytes(&download.url, 200 * 1024 * 1024)?;
    if let Some(expected) = &download.sha256 {
        let actual: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(CoreError::Network("el SHA-256 no coincide; descarga descartada".into()));
        }
    }
    let ext = if data.starts_with(b"PK") {
        "zip"
    } else if data.starts_with(b"\x1f\x8b") {
        "tar.gz"
    } else if data.starts_with(b"\xfd7zXZ\0") {
        "tar.xz"
    } else if data.starts_with(b"BZh") {
        "tar.bz2"
    } else {
        match crate::format::sniff(&data) {
            Some(crate::format::Kind::Cur) => "cur",
            Some(crate::format::Kind::Ani) => "ani",
            None => {
                return Err(CoreError::Network(
                    "la descarga no es un formato de cursor compatible".into(),
                ))
            }
        }
    };
    let staging = Staging::new()?;
    let stem: String = download
        .label
        .trim_end_matches(".zip")
        .trim_end_matches(".tar.gz")
        .trim_end_matches(".tar.xz")
        .trim_end_matches(".tar.bz2")
        .trim_end_matches(".cur")
        .trim_end_matches(".ani")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_ ".contains(c) {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    let path = staging
        .0
        .join(format!("{}.{ext}", if stem.is_empty() { "descarga" } else { &stem }));
    std::fs::write(&path, data).map_err(|e| CoreError::io(&path, e))?;
    importer::import(&[path], source)
}

pub fn install_url(url: &str) -> Result<Report> {
    let label = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or("descarga");
    install(
        &Download {
            label: label.to_string(),
            url: url.trim().to_string(),
            sha256: None,
        },
        url.trim(),
    )
}
