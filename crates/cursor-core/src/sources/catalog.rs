use super::{http, CursorSource, Download, RemotePack};
use crate::{format, CoreError, Result};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Catalog {
    packs: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    url: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    license: String,
    #[serde(default)]
    sha256: Option<String>,
}

pub struct CatalogSource {
    pub location: String,
}

impl CatalogSource {
    fn load(&self) -> Result<Vec<Entry>> {
        let text = if self.location.starts_with("https://") {
            http::get_cached(&self.location)?
        } else {
            let data = format::read_limited(Path::new(&self.location), 8 * 1024 * 1024)?;
            String::from_utf8_lossy(&data).into_owned()
        };
        let catalog: Catalog =
            serde_json::from_str(&text).map_err(|e| CoreError::Network(format!("catálogo no válido: {e}")))?;
        Ok(catalog.packs)
    }
}

impl CursorSource for CatalogSource {
    fn name(&self) -> String {
        self.location.clone()
    }

    fn search(&self, query: &str) -> Result<Vec<RemotePack>> {
        let q = query.trim().to_lowercase();
        Ok(self
            .load()?
            .into_iter()
            .filter(|e| {
                q.is_empty()
                    || format!("{} {} {}", e.name, e.author, e.description)
                        .to_lowercase()
                        .contains(&q)
            })
            .map(|e| RemotePack {
                key: e.url,
                name: e.name,
                author: e.author,
                description: e.description,
                license: e.license,
            })
            .collect())
    }

    fn downloads(&self, pack: &RemotePack) -> Result<Vec<Download>> {
        let entry = self
            .load()?
            .into_iter()
            .find(|e| e.url == pack.key && e.name == pack.name)
            .ok_or_else(|| CoreError::Network("la entrada ya no está en el catálogo".into()))?;
        let label = format!("{}.zip", entry.name);
        Ok(vec![Download {
            label,
            url: entry.url,
            sha256: entry.sha256,
        }])
    }
}
