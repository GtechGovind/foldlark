//! What the user changed in the right-click menu of one kind of file. Only names of entries, nothing is drawn here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Settings;

/// The changes for one kind. Entries that it does not name stay as the app made them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuEdit {
    /// Such as ".txt", "folder" or "several".
    pub kind: String,
    pub hidden: Vec<String>,
    /// Other words for an entry.
    pub names: BTreeMap<String, String>,
    /// Always at the top, in this order.
    pub pinned: Vec<String>,
    /// On the first level, though the app has them in "More" or "Other apps".
    pub first: Vec<String>,
    /// In "More", though the app has them on the first level.
    pub more: Vec<String>,
    /// The entries of the first level in the user's order. The first part has the buttons at the top. Empty as long as none was moved.
    pub parts: Vec<Vec<String>>,
}

impl MenuEdit {
    fn is_empty(&self) -> bool {
        *self == Self { kind: self.kind.clone(), ..Self::default() }
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.iter().any(|hidden| hidden == id)
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.pinned.iter().any(|pinned| pinned == id)
    }

    pub fn show(&mut self, id: &str, is_shown: bool) {
        set(&mut self.hidden, id, !is_shown);
    }

    pub fn pin(&mut self, id: &str, is_pinned: bool) {
        set(&mut self.pinned, id, is_pinned);
    }

    /// Puts an entry on the first level or takes it from there. `is_usual` says that the app itself has it there.
    pub fn raise(&mut self, id: &str, is_first: bool, is_usual: bool) {
        set(&mut self.first, id, is_first && !is_usual);
        set(&mut self.more, id, !is_first && is_usual);
        if !is_first {
            self.pin(id, false);
        }
    }

    /// An empty name gives the entry its own one back.
    pub fn rename(&mut self, id: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            self.names.remove(id);
        } else {
            self.names.insert(id.into(), name.into());
        }
    }

    /// Moves an entry by one place. `parts` is how the menu is shown now, without what is pinned.
    pub fn shift(&mut self, mut parts: Vec<Vec<String>>, id: &str, is_down: bool) {
        let step = |at: usize| if is_down { at + 1 } else { at.wrapping_sub(1) };
        if let Some(at) = self.pinned.iter().position(|pinned| pinned == id) {
            if step(at) < self.pinned.len() {
                self.pinned.swap(at, step(at));
            }
            return;
        }
        let Some((part, at)) = find(&parts, id) else { return };
        if step(at) < parts[part].len() {
            parts[part].swap(at, step(at));
        } else if can_shift(&parts, id, is_down) {
            // Over the line into the next part. The buttons at the top stay among themselves.
            let id = parts[part].remove(at);
            let next = &mut parts[step(part)];
            next.insert(if is_down { 0 } else { next.len() }, id);
        }
        // The first part stays, also when it has no buttons.
        let mut number = 0;
        parts.retain(|part| {
            number += 1;
            number == 1 || !part.is_empty()
        });
        self.parts = parts;
    }
}

/// Whether [`MenuEdit::shift`] would do anything to an entry that is not pinned.
pub fn can_shift(parts: &[Vec<String>], id: &str, is_down: bool) -> bool {
    let Some((part, at)) = find(parts, id) else { return false };
    match is_down {
        true => at + 1 < parts[part].len() || (part > 0 && part + 1 < parts.len()),
        false => at > 0 || part > 1,
    }
}

fn find(parts: &[Vec<String>], id: &str) -> Option<(usize, usize)> {
    parts.iter().enumerate().find_map(|(part, ids)| Some((part, ids.iter().position(|known| known == id)?)))
}

fn set(list: &mut Vec<String>, id: &str, is_in: bool) {
    list.retain(|known| known != id);
    if is_in {
        list.push(id.into());
    }
}

impl Settings {
    /// The changes for this kind, empty when there are none.
    pub fn menu(&self, kind: &str) -> MenuEdit {
        let known = self.menus.iter().find(|menu| menu.kind == kind).cloned();
        known.unwrap_or_else(|| MenuEdit { kind: kind.into(), ..MenuEdit::default() })
    }

    /// Replaces the changes for a kind. Empty ones are forgotten, and the menu is as the app made it.
    pub fn set_menu(&mut self, menu: MenuEdit) {
        self.menus.retain(|known| known.kind != menu.kind);
        if !menu.is_empty() {
            self.menus.push(menu);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/menus.rs"]
mod tests;
