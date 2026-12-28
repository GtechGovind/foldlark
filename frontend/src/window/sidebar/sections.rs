//! The sections of the sidebar: their order, which are folded and which are hidden.

use backend_core::settings::Settings;
use serde_json::{Value, json};

/// Our field in the settings file.
const FIELD: &str = "sidebar";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Pinned,
    Drives,
    Elsewhere,
    Tags,
    Collections,
    /// The folder tree.
    Folders,
}

impl Section {
    const ALL: [Self; 6] = [Self::Pinned, Self::Drives, Self::Elsewhere, Self::Tags, Self::Collections, Self::Folders];

    /// Its name in the settings file.
    fn id(self) -> &'static str {
        match self {
            Self::Pinned => "pinned",
            Self::Drives => "drives",
            Self::Elsewhere => "elsewhere",
            Self::Tags => "tags",
            Self::Collections => "collections",
            Self::Folders => "folders",
        }
    }

    /// The key of its title in `assets/languages`.
    pub fn title(self) -> &'static str {
        match self {
            Self::Pinned => "window.section.pinned",
            Self::Drives => "window.section.drives",
            Self::Elsewhere => "window.section.elsewhere",
            Self::Tags => "window.section.tags",
            Self::Collections => "window.section.collections",
            Self::Folders => "window.section.folders",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub section: Section,
    pub is_folded: bool,
    pub is_hidden: bool,
}

/// All sections in the user's order, each once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sections(pub [Shown; 6]);

impl Sections {
    /// Takes what makes sense from the file. The rest is as it is for a new user.
    pub fn read(settings: &Settings) -> Self {
        let saved = settings.other.get(FIELD).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let mut sections = Section::ALL.map(|section| {
            let own = saved.iter().find(|entry| entry["section"] == section.id());
            let is = |name: &str| own.is_some_and(|entry| entry[name] == true);
            // The tree reads folders, so it waits until somebody wants it.
            let is_folded = is("folded") || own.is_none() && section == Section::Folders;
            Shown { section, is_folded, is_hidden: is("hidden") }
        });
        // Sections the file does not name come last.
        sections.sort_by_key(|shown| {
            saved.iter().position(|entry| entry["section"] == shown.section.id()).unwrap_or(usize::MAX)
        });
        Self(sections)
    }

    pub fn write(&self, settings: &mut Settings) {
        let entry =
            |shown: Shown| json!({"section": shown.section.id(), "folded": shown.is_folded, "hidden": shown.is_hidden});
        settings.other.insert(FIELD.into(), self.0.map(entry).to_vec().into());
    }

    pub fn change(&mut self, section: Section, change: impl FnOnce(&mut Shown)) {
        if let Some(shown) = self.0.iter_mut().find(|shown| shown.section == section) {
            change(shown);
        }
    }

    /// Puts a section where another one is. The ones between move up.
    pub fn move_to(&mut self, section: Section, target: Section) {
        let place = |wanted| self.0.iter().position(|shown| shown.section == wanted);
        if let (Some(from), Some(to)) = (place(section), place(target)) {
            if from < to {
                self.0[from..=to].rotate_left(1);
            } else {
                self.0[to..=from].rotate_right(1);
            }
        }
    }

    /// The visible section before or after this one, for moving it with the keyboard.
    pub fn neighbour(&self, section: Section, after: bool) -> Option<Section> {
        let visible: Vec<Section> = self.0.iter().filter(|shown| !shown.is_hidden).map(|shown| shown.section).collect();
        let at = visible.iter().position(|other| *other == section)?;
        visible.get(if after { at + 1 } else { at.checked_sub(1)? }).copied()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/sidebar/sections.rs"]
mod tests;
