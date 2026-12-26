use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    Normal,
    IBeam,
    Wait,
    Cross,
    Up,
    SizeNwse,
    SizeNesw,
    SizeWe,
    SizeNs,
    SizeAll,
    No,
    Hand,
    AppStarting,
}

impl Role {
    pub const ALL: [Role; 13] = [
        Role::Normal,
        Role::IBeam,
        Role::Wait,
        Role::Cross,
        Role::Up,
        Role::SizeNwse,
        Role::SizeNesw,
        Role::SizeWe,
        Role::SizeNs,
        Role::SizeAll,
        Role::No,
        Role::Hand,
        Role::AppStarting,
    ];

    pub const fn ocr_id(self) -> u32 {
        match self {
            Role::Normal => 32512,
            Role::IBeam => 32513,
            Role::Wait => 32514,
            Role::Cross => 32515,
            Role::Up => 32516,
            Role::SizeNwse => 32642,
            Role::SizeNesw => 32643,
            Role::SizeWe => 32644,
            Role::SizeNs => 32645,
            Role::SizeAll => 32646,
            Role::No => 32648,
            Role::Hand => 32649,
            Role::AppStarting => 32650,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Role::Normal => "Normal",
            Role::IBeam => "Texto",
            Role::Wait => "Ocupado",
            Role::Cross => "Precisión",
            Role::Up => "Alternativo",
            Role::SizeNwse => "Diagonal ↘",
            Role::SizeNesw => "Diagonal ↙",
            Role::SizeWe => "Horizontal",
            Role::SizeNs => "Vertical",
            Role::SizeAll => "Mover",
            Role::No => "No disponible",
            Role::Hand => "Enlace",
            Role::AppStarting => "En segundo plano",
        }
    }

    pub fn from_registry_name(name: &str) -> Option<Role> {
        Some(match name.to_ascii_lowercase().as_str() {
            "arrow" => Role::Normal,
            "ibeam" => Role::IBeam,
            "wait" => Role::Wait,
            "crosshair" => Role::Cross,
            "uparrow" => Role::Up,
            "sizenwse" => Role::SizeNwse,
            "sizenesw" => Role::SizeNesw,
            "sizewe" => Role::SizeWe,
            "sizens" => Role::SizeNs,
            "sizeall" => Role::SizeAll,
            "no" => Role::No,
            "hand" => Role::Hand,
            "appstarting" => Role::AppStarting,
            _ => return None,
        })
    }

    pub fn guess(name: &str) -> Option<Role> {
        let lower = name.to_lowercase();
        let stem = match lower.rsplit_once('.') {
            Some((s, "cur" | "ani")) => s,
            _ => lower.as_str(),
        };
        let joined: String = stem.chars().filter(|c| c.is_alphanumeric()).collect();
        let tokens: Vec<&str> = stem
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect();
        let has = |keys: &[&str]| keys.iter().any(|k| joined.contains(k));
        let tok = |keys: &[&str]| keys.iter().any(|k| tokens.contains(k) || joined == *k);

        if has(&["help", "handwriting", "nwpen", "person", "zoom", "grabbing", "ayuda"])
            || tok(&["pen", "pin", "pan", "grab"])
        {
            return None;
        }

        Some(
            if has(&[
                "appstarting",
                "working",
                "background",
                "progress",
                "halfbusy",
                "segundoplano",
            ]) || tok(&["work"])
            {
                Role::AppStarting
            } else if has(&["unavail", "notallowed", "forbidden", "nodrop", "prohib"]) || tok(&["no"]) {
                Role::No
            } else if has(&[
                "nwse",
                "dgn1",
                "dng1",
                "diag1",
                "diagonal1",
                "fdiag",
                "nwresize",
                "diagonalresize1",
            ]) {
                Role::SizeNwse
            } else if has(&[
                "nesw",
                "dgn2",
                "dng2",
                "diag2",
                "diagonal2",
                "bdiag",
                "neresize",
                "diagonalresize2",
            ]) {
                Role::SizeNesw
            } else if has(&["sizeall", "move", "fleur", "allscroll", "mover"]) {
                Role::SizeAll
            } else if has(&["sizens", "vert", "nsresize", "updown", "sizever"]) || tok(&["ns"]) {
                Role::SizeNs
            } else if has(&["sizewe", "horz", "horiz", "ewresize", "leftright", "sizehor"]) || tok(&["we", "ew"]) {
                Role::SizeWe
            } else if has(&["uparrow", "alternate", "altselect"]) || tok(&["up", "alt"]) {
                Role::Up
            } else if has(&["link", "hand", "enlace"]) {
                Role::Hand
            } else if has(&["cross", "precision"]) {
                Role::Cross
            } else if has(&["ibeam", "beam", "text", "xterm", "texto"]) {
                Role::IBeam
            } else if has(&["busy", "wait", "watch", "loading", "ocupado"]) {
                Role::Wait
            } else if has(&["normal", "arrow", "pointer", "default", "leftptr"]) {
                Role::Normal
            } else {
                return None;
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heuristics() {
        for (name, role) in [
            ("Pointer.cur", Some(Role::Normal)),
            ("normal select.cur", Some(Role::Normal)),
            ("Text.cur", Some(Role::IBeam)),
            ("Busy.ani", Some(Role::Wait)),
            ("Work.ani", Some(Role::AppStarting)),
            ("working in background.ani", Some(Role::AppStarting)),
            ("Link.cur", Some(Role::Hand)),
            ("Unavailiable.cur", Some(Role::No)),
            ("Dgn1.cur", Some(Role::SizeNwse)),
            ("Diagonal_2.cur", Some(Role::SizeNesw)),
            ("Vertical.cur", Some(Role::SizeNs)),
            ("Alternate.cur", Some(Role::Up)),
            ("Handwriting.cur", None),
            ("Help.cur", None),
        ] {
            assert_eq!(Role::guess(name), role, "{name}");
        }
    }
}
