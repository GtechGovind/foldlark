//! Add-ons that other people wrote: what they say about themselves in `addon.json`, and what the user agreed to.
//!
//! What is saved here is what the user said yes to. An add-on that wants more has to be installed again.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::{Settings, Trouble};
use crate::operations::names::check_name;

/// The version of the interface for add-ons. Add-ons for a higher one need a newer app.
pub const INTERFACE: u32 = 1;
/// The name of the file in each add-on.
pub const MANIFEST: &str = "addon.json";
/// The most files that one action gets.
pub const MOST_ITEMS: usize = 1000;

const LONGEST_ID: usize = 40;
const LONGEST_VERSION: usize = 20;
const LONGEST_NAME: usize = 50;
const LONGEST_ENDING: usize = 16;
const MOST_ACTIONS: usize = 10;
const MOST_COLUMNS: usize = 3;
const MOST_VIEWERS: usize = 10;
const MOST_ENDINGS: usize = 50;

/// All of `addon.json`. A field that this version does not know is refused, because it may matter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub interface: u32,
    /// Such as "example.line-count". It never changes, and is the name of its folder.
    pub id: String,
    pub name: String,
    pub version: String,
    /// The program beside `addon.json`.
    pub program: String,
    pub wants: Vec<Want>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<AddedAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<AddedColumn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub viewers: Vec<AddedViewer>,
}

/// What an add-on can ask for. There is nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Want {
    /// Names, sizes and dates of the items it is asked about.
    Names,
    /// What is in the files it is asked about.
    Read,
    /// The app saves new files that it made, after asking.
    Write,
}

/// A row in the right-click menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedAction {
    pub id: String,
    pub name: String,
    /// The endings of the files it is for, in small letters and without a dot. None means all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endings: Vec<String>,
    /// Whether it is for folders too. It gets nothing of what is in them.
    #[serde(default)]
    pub folders: bool,
}

/// A column in the file list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedColumn {
    pub id: String,
    pub name: String,
    /// The files it is for. None means all. Folders have nothing in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endings: Vec<String>,
}

/// A preview for files that the app itself cannot show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedViewer {
    pub id: String,
    pub endings: Vec<String>,
}

/// An installed add-on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    /// As it was when the user said yes.
    pub manifest: Manifest,
    #[serde(default)]
    pub is_off: bool,
    /// Why the app switched it off.
    #[serde(default)]
    pub trouble: Option<Trouble>,
}

impl Manifest {
    /// Reads `addon.json`. An error is a short fixed reason.
    pub fn read(text: &[u8]) -> Result<Self, &'static str> {
        #[derive(Deserialize)]
        struct Version {
            interface: u32,
        }
        let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
        // First alone, because the rest may be written in a way that only a newer app knows.
        let version: Version = serde_json::from_slice(text).map_err(|_| "addon_unreadable")?;
        if version.interface > INTERFACE {
            return Err("addon_too_new");
        }
        let manifest: Self = serde_json::from_slice(text).map_err(|_| "addon_unreadable")?;
        manifest.check()?;
        Ok(manifest)
    }

    /// Whether everything in it can be used. Ids and names become parts of paths and texts on the screen.
    pub fn check(&self) -> Result<(), &'static str> {
        let has_ids = !self.actions.is_empty() || !self.columns.is_empty() || !self.viewers.is_empty();
        let names = self.actions.iter().map(|one| &one.name).chain(self.columns.iter().map(|one| &one.name));
        let endings = self.actions.iter().map(|one| &one.endings).chain(self.columns.iter().map(|one| &one.endings));
        let is_good = self.interface == INTERFACE
            && is_id(&self.id)
            && self.id.contains('.')
            && is_folder(&self.version, LONGEST_VERSION)
            && is_folder(&self.program, LONGEST_NAME)
            && self.program.to_ascii_lowercase().ends_with(".exe")
            && is_name(&self.name)
            && names.into_iter().all(|name| is_name(name))
            && has_ids
            && self.actions.len() <= MOST_ACTIONS
            && self.columns.len() <= MOST_COLUMNS
            && self.viewers.len() <= MOST_VIEWERS
            && are_different(self.actions.iter().map(|one| &one.id))
            && are_different(self.columns.iter().map(|one| &one.id))
            && are_different(self.viewers.iter().map(|one| &one.id))
            && endings.chain(self.viewers.iter().map(|one| &one.endings)).all(|endings| are_endings(endings))
            && self.viewers.iter().all(|viewer| !viewer.endings.is_empty());
        // Without them it could only guess, and the user would wonder why it does not work.
        let has_wants = (self.columns.is_empty() || self.wants(Want::Names) || self.wants(Want::Read))
            && (self.viewers.is_empty() || self.wants(Want::Read));
        if is_good && has_wants { Ok(()) } else { Err("addon_unreadable") }
    }

    pub fn wants(&self, want: Want) -> bool {
        self.wants.contains(&want)
    }

    /// What this one wants that `old` did not. Each only once.
    pub fn new_wants(&self, old: Option<&Self>) -> Vec<Want> {
        let all = [Want::Names, Want::Read, Want::Write];
        all.into_iter().filter(|want| self.wants(*want) && !old.is_some_and(|old| old.wants(*want))).collect()
    }
}

impl AddedAction {
    /// Whether it is for all of these items: their names, and whether each is a folder.
    pub fn is_for<'a>(&self, items: impl IntoIterator<Item = (&'a str, bool)>) -> bool {
        let mut count = 0;
        items.into_iter().all(|(name, is_folder)| {
            count += 1;
            count <= MOST_ITEMS && if is_folder { self.folders } else { has_ending(name, &self.endings) }
        }) && count > 0
    }
}

impl AddedColumn {
    pub fn is_for(&self, name: &str) -> bool {
        has_ending(name, &self.endings)
    }
}

impl AddedViewer {
    pub fn is_for(&self, name: &str) -> bool {
        has_ending(name, &self.endings)
    }
}

impl Extension {
    /// Whether it may run. The settings can be edited by hand, so what they hold is checked again.
    pub fn is_on(&self) -> bool {
        !self.is_off && self.manifest.check().is_ok()
    }
}

impl Settings {
    /// The add-ons that may run.
    pub fn extensions_on(&self) -> impl Iterator<Item = &Manifest> {
        self.extensions.iter().filter(|extension| extension.is_on()).map(|extension| &extension.manifest)
    }

    /// Puts an add-on on the list, in place of its older version, and switches it on.
    pub fn add_extension(&mut self, manifest: Manifest) {
        let new = Extension { manifest, is_off: false, trouble: None };
        match self.extensions.iter_mut().find(|old| old.manifest.id == new.manifest.id) {
            Some(old) => *old = new,
            None => self.extensions.push(new),
        }
    }

    /// Switches it off, or on again. Then its trouble is forgotten.
    pub fn use_extension(&mut self, id: &str, is_on: bool) {
        if let Some(extension) = self.extensions.iter_mut().find(|extension| extension.manifest.id == id) {
            extension.is_off = !is_on;
            if is_on {
                extension.trouble = None;
            }
        }
    }

    /// Switches it off because of what it did.
    pub fn stop_extension(&mut self, id: &str, trouble: Trouble) {
        self.use_extension(id, false);
        if let Some(extension) = self.extensions.iter_mut().find(|extension| extension.manifest.id == id) {
            extension.trouble = Some(trouble);
        }
    }

    pub fn remove_extension(&mut self, id: &str) {
        self.extensions.retain(|extension| extension.manifest.id != id);
    }
}

/// Leaves out what this version cannot read, so that one add-on never makes all settings unreadable.
pub(super) fn readable<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Extension>, D::Error> {
    let all = Vec::<Value>::deserialize(from)?;
    Ok(all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect())
}

fn has_ending(name: &str, endings: &[String]) -> bool {
    let ending = || name.rsplit_once('.').map_or("", |(_, ending)| ending);
    endings.is_empty() || endings.iter().any(|known| ending().eq_ignore_ascii_case(known))
}

fn are_endings(endings: &[String]) -> bool {
    let is_letter = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit();
    let is_one = |ending: &String| (1..=LONGEST_ENDING).contains(&ending.len()) && ending.chars().all(is_letter);
    endings.len() <= MOST_ENDINGS && endings.iter().all(is_one)
}

/// Small letters, digits, `-`, and dots between them.
fn is_id(id: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-';
    is_folder(id, LONGEST_ID) && id.split('.').all(|part| !part.is_empty() && part.chars().all(is_letter))
}

fn are_different<'a>(ids: impl Iterator<Item = &'a String>) -> bool {
    let mut seen = Vec::new();
    ids.into_iter().all(|id| {
        let is_new = !seen.contains(&id);
        seen.push(id);
        is_new && is_id(id)
    })
}

/// Whether it can be the name of a folder or a file, and shows what it is.
fn is_folder(name: &str, longest: usize) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || "-._ ".contains(letter);
    name.len() <= longest && !name.starts_with(['.', ' ']) && name.chars().all(is_letter) && check_name(name).is_ok()
}

/// Words that go on the screen. Signs that nobody sees could make them look like others.
fn is_name(name: &str) -> bool {
    let is_hidden = |letter: char| {
        letter.is_control()
            || matches!(letter, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    !name.trim().is_empty() && name.chars().count() <= LONGEST_NAME && !name.chars().any(is_hidden)
}

#[cfg(test)]
#[path = "../../tests/unit/settings/extensions.rs"]
mod tests;
