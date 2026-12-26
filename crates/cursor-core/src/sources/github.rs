use super::{http, CursorSource, Download, RemotePack};
use crate::{CoreError, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;

const FEATURED: [(&str, &str, &str); 4] = [
    (
        "ful1e5/Bibata_Cursor",
        "Bibata: cursores redondeados o rectos, varios colores",
        "GPL-3.0",
    ),
    ("ful1e5/apple_cursor", "Cursores estilo macOS", "GPL-3.0"),
    ("ful1e5/BreezeX_Cursor", "Breeze extendido (KDE)", "GPL-3.0"),
    ("ful1e5/Google_Cursor", "Cursores estilo Google Dot", "GPL-3.0"),
];

#[derive(Deserialize)]
struct Search {
    items: Vec<Repo>,
}

#[derive(Deserialize)]
struct Repo {
    full_name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    license: Option<License>,
    #[serde(default)]
    default_branch: String,
}

#[derive(Deserialize)]
struct License {
    #[serde(default)]
    spdx_id: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

fn json<T: DeserializeOwned>(url: &str) -> Result<T> {
    serde_json::from_str(&http::get_cached(url)?).map_err(|e| CoreError::Network(format!("JSON inesperado: {e}")))
}

fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn remote(full_name: String, description: String, license: String) -> RemotePack {
    let author = full_name.split('/').next().unwrap_or_default().to_string();
    let name = full_name.split('/').nth(1).unwrap_or(&full_name).to_string();
    RemotePack {
        name,
        description,
        author,
        license,
        key: full_name,
    }
}

pub struct GitHubSource;

impl CursorSource for GitHubSource {
    fn name(&self) -> String {
        "GitHub".into()
    }

    fn search(&self, query: &str) -> Result<Vec<RemotePack>> {
        if query.trim().is_empty() {
            return Ok(FEATURED
                .iter()
                .map(|(r, d, l)| remote((*r).into(), (*d).into(), (*l).into()))
                .collect());
        }
        let q = format!("{}+cursor+in%3Aname%2Cdescription%2Ctopics", encode(query.trim()));
        let url = format!("https://api.github.com/search/repositories?q={q}&sort=stars&per_page=20");
        Ok(json::<Search>(&url)?
            .items
            .into_iter()
            .map(|r| {
                let license = r
                    .license
                    .and_then(|l| l.spdx_id)
                    .unwrap_or_else(|| "sin especificar".into());
                remote(r.full_name, r.description.unwrap_or_default(), license)
            })
            .collect())
    }

    fn downloads(&self, pack: &RemotePack) -> Result<Vec<Download>> {
        let repo = &pack.key;
        let valid = repo.split('/').count() == 2
            && repo.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
            && !repo.contains("..");
        if !valid {
            return Err(CoreError::Network("nombre de repositorio no válido".into()));
        }
        let release = json::<Release>(&format!("https://api.github.com/repos/{repo}/releases/latest"));
        match release {
            Ok(r) => {
                let zips: Vec<Asset> = r
                    .assets
                    .into_iter()
                    .filter(|a| a.name.to_lowercase().ends_with(".zip"))
                    .collect();
                let windows = zips.iter().any(|a| a.name.to_lowercase().contains("win"));
                let list: Vec<Download> = zips
                    .into_iter()
                    .filter(|a| !windows || a.name.to_lowercase().contains("win"))
                    .map(|a| Download {
                        label: a.name,
                        url: a.browser_download_url,
                        sha256: a.digest.and_then(|d| d.strip_prefix("sha256:").map(str::to_string)),
                    })
                    .collect();
                if !list.is_empty() {
                    return Ok(list);
                }
            }
            Err(CoreError::Network(m)) if m == "HTTP 404" => {}
            Err(e) => return Err(e),
        }
        let info: Repo = json(&format!("https://api.github.com/repos/{repo}"))?;
        Ok(vec![Download {
            label: format!("{}-{}.zip", pack.name, info.default_branch),
            url: format!(
                "https://codeload.github.com/{repo}/zip/refs/heads/{}",
                info.default_branch
            ),
            sha256: None,
        }])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn encodes_query() {
        assert_eq!(super::encode("a b&c"), "a%20b%26c");
    }
}
