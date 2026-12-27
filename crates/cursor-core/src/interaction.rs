use crate::packs::Manifest;
use crate::Role;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum State {
    Pressed,
    Dragging,
    Released,
}

impl State {
    pub const ALL: [State; 3] = [State::Pressed, State::Dragging, State::Released];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interaction {
    pub release_ms: u32,
    pub right_click: bool,
    pub middle_click: bool,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            release_ms: 300,
            right_click: true,
            middle_click: false,
        }
    }
}

impl Interaction {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// `None` es el cursor en reposo.
pub type Phase = Option<State>;

fn lookup(m: &Manifest, phase: Phase, role: Role) -> Option<&String> {
    let state = phase?;
    m.state_file(state, role).or_else(|| match state {
        State::Dragging => m.state_file(State::Pressed, role),
        _ => None,
    })
}

#[derive(Debug, Default, PartialEq)]
pub struct Change {
    /// Hay que volver a cargar todo antes, porque un rol vuelve al cursor de Windows.
    pub reset: bool,
    pub set: Vec<(Role, String)>,
}

pub fn change(m: &Manifest, from: Phase, to: Phase) -> Change {
    let reset = Role::ALL
        .into_iter()
        .any(|r| lookup(m, from, r).is_some() && lookup(m, to, r).is_none() && !m.files.contains_key(&r));
    let set = Role::ALL
        .into_iter()
        .filter_map(|r| {
            let old = lookup(m, from, r);
            let new = lookup(m, to, r);
            let file = if reset {
                new
            } else if old == new {
                None
            } else {
                new.or_else(|| m.files.get(&r))
            };
            file.map(|f| (r, f.clone()))
        })
        .collect();
    Change { reset, set }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_and_goes_back() {
        let mut m = Manifest::default();
        m.files.insert(Role::Normal, "n.cur".into());
        m.states
            .entry(State::Pressed)
            .or_default()
            .insert(Role::Normal, "p.cur".into());
        let down = change(&m, None, Some(State::Pressed));
        assert_eq!(down.set, vec![(Role::Normal, "p.cur".to_string())]);
        assert_eq!(
            change(&m, Some(State::Pressed), Some(State::Dragging)),
            Change::default()
        );
        let up = change(&m, Some(State::Dragging), None);
        assert_eq!((up.reset, up.set), (false, vec![(Role::Normal, "n.cur".to_string())]));
        m.states
            .entry(State::Pressed)
            .or_default()
            .insert(Role::Hand, "h.cur".into());
        assert!(change(&m, Some(State::Pressed), None).reset);
    }
}
