use crate::Role;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Default)]
pub struct Scheme {
    pub name: Option<String>,

    pub files: BTreeMap<Role, String>,
}

const ORDER: [Option<Role>; 15] = [
    Some(Role::Normal),
    None,
    Some(Role::AppStarting),
    Some(Role::Wait),
    Some(Role::Cross),
    Some(Role::IBeam),
    None,
    Some(Role::No),
    Some(Role::SizeNs),
    Some(Role::SizeWe),
    Some(Role::SizeNwse),
    Some(Role::SizeNesw),
    Some(Role::SizeAll),
    Some(Role::Up),
    Some(Role::Hand),
];

pub fn decode_text(data: &[u8]) -> String {
    match data {
        [0xff, 0xfe, rest @ ..] => {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .filter_map(|c| c.try_into().ok())
                .map(u16::from_le_bytes)
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(data) {
            Ok(s) => s.to_string(),
            Err(_) => data.iter().map(|&b| char::from(b)).collect(),
        },
    }
}

fn fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(String::new()),
            ';' if !quoted => break,
            _ => {
                if let Some(last) = out.last_mut() {
                    last.push(c);
                }
            }
        }
    }
    out.iter().map(|s| s.trim().to_string()).collect()
}

fn expand(value: &str, strings: &HashMap<String, String>) -> String {
    let parts: Vec<&str> = value.split('%').collect();

    parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i % 2 == 0 {
                (*p).to_string()
            } else {
                strings.get(&p.to_lowercase()).cloned().unwrap_or_default()
            }
        })
        .collect()
}

fn file_name(value: &str) -> Option<String> {
    let name = value.rsplit(['\\', '/']).next()?.trim();
    let lower = name.to_lowercase();
    (lower.ends_with(".cur") || lower.ends_with(".ani")).then(|| name.to_string())
}

pub fn parse(text: &str) -> Scheme {
    let mut section = String::new();
    let mut strings: HashMap<String, String> = HashMap::new();
    let mut ordered_keys = Vec::new();
    let mut registry = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.split(']').next()) {
            section = name.to_lowercase();
        } else if section == "strings" {
            if let Some((k, v)) = line.split_once('=') {
                let value = fields(v).first().cloned().unwrap_or_default();
                let key = k.trim().to_lowercase();
                ordered_keys.push(key.clone());
                strings.insert(key, value);
            }
        } else if line.to_ascii_uppercase().starts_with("HK") {
            registry.push(fields(line));
        }
    }

    let mut scheme = Scheme {
        name: strings.get("scheme_name").filter(|s| !s.is_empty()).cloned(),
        ..Scheme::default()
    };
    let mut positional: Vec<String> = Vec::new();
    for f in &registry {
        let (Some(key), Some(value_name), Some(data)) = (f.get(1), f.get(2), f.get(4)) else {
            continue;
        };
        let key = key.to_lowercase();
        if key.ends_with(r"control panel\cursors") {
            if let (Some(role), Some(file)) = (Role::from_registry_name(value_name), file_name(&expand(data, &strings)))
            {
                scheme.files.entry(role).or_insert(file);
            }
        } else if key.ends_with(r"cursors\schemes") {
            let joined = f.get(4..).unwrap_or_default().join(",");
            positional = joined.split(',').map(|p| expand(p, &strings)).collect();
            if scheme.name.is_none() {
                scheme.name = Some(expand(value_name, &strings)).filter(|s| !s.is_empty());
            }
        }
    }
    for key in &ordered_keys {
        if let (Some(role), Some(file)) = (Role::guess(key), strings.get(key).and_then(|v| file_name(v))) {
            scheme.files.entry(role).or_insert(file);
        }
    }
    if scheme.files.len() < 3 {
        for (role, value) in ORDER.iter().zip(&positional) {
            if let (Some(role), Some(file)) = (role, file_name(value)) {
                scheme.files.entry(*role).or_insert(file);
            }
        }
    }
    scheme
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_scheme() {
        let s = parse(
            "[Scheme.Reg]\nHKCU,\"Control Panel\\Cursors\\Schemes\",\"%N%\",,\"%10%\\x\\a.cur,%10%\\x\\h.cur,%10%\\x\\w.ani,%10%\\x\\b.ani,%10%\\x\\c.cur,%10%\\x\\t.cur,%10%\\x\\p.cur,%10%\\x\\n.cur\"\n[Strings]\nN=\"Mi tema\"\n",
        );
        assert_eq!(s.name.as_deref(), Some("Mi tema"));
        assert_eq!(s.files.get(&Role::Normal).map(String::as_str), Some("a.cur"));
        assert_eq!(s.files.get(&Role::No).map(String::as_str), Some("n.cur"));
    }

    #[test]
    fn named_lines_win() {
        let s = parse(
            "[Wreg]\nHKCU,\"Control Panel\\Cursors\",Arrow,0x00020000,\"%10%\\%D%\\%pointer%\"\n[Strings]\nD=\"Cursors\\X\"\npointer = \"P.cur\"\ndng1 = \"D1.cur\"\n",
        );
        assert_eq!(s.files.get(&Role::Normal).map(String::as_str), Some("P.cur"));
        assert_eq!(s.files.get(&Role::SizeNwse).map(String::as_str), Some("D1.cur"));
    }
}
