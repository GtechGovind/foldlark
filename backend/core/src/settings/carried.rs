//! Settings that travel: exported to a file, or shared between PCs through a folder that the user keeps in step.

use std::{collections::BTreeMap, time::SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Settings, SettingsError, file::is_usable};

/// What belongs to one PC only: its drives, its windows and what runs there.
const STAYS: [&str; 18] = [
    "window",
    "index",
    "index_skips",
    "keep_running",
    "start_with_windows",
    "from_explorer",
    "not_on_taskbar",
    "shared_folder",
    "show_frame_times",
    "photo_folders",
    "import_folder",
    "add_ons",
    "extensions",
    "text_index",
    "text_index_folders",
    "welcomed",
    "receive_nearby",
    "known_devices",
];

/// The settings as they are in a shared folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Carried {
    /// How many times each PC has saved, by its id. Tells whether one version knows of the other.
    pub saves: BTreeMap<String, u64>,
    /// Milliseconds since 1970 on the clock of the PC that saved last.
    pub saved_at: u64,
    pub settings: Map<String, Value>,
}

/// What a PC remembers about the sharing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    /// The name of this PC among those that share. Made up, so it says nothing about the PC.
    pub pc: String,
    /// The version it last wrote or took.
    pub ours: Carried,
}

/// How two versions of the settings stand to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meeting {
    Same,
    /// Ours came later and knows theirs.
    Ours,
    /// Theirs came later and knows ours.
    Theirs,
    /// Both were changed without knowing of the other. The newest one wins, the other is kept as a copy.
    Both {
        ours_is_newer: bool,
    },
}

impl Carried {
    pub fn read(text: &[u8]) -> Result<Self, SettingsError> {
        serde_json::from_slice(text).map_err(|_| SettingsError::Broken)
    }

    pub fn write(&self) -> Result<Vec<u8>, SettingsError> {
        serde_json::to_vec_pretty(self).map_err(|_| SettingsError::Failed)
    }

    /// Takes over what the user changed on the PC `pc`. False when nothing did.
    pub fn save(&mut self, settings: &Settings, pc: &str, now: SystemTime) -> bool {
        let new = settings.to_carry();
        if new == self.settings {
            return false;
        }
        self.settings = new;
        *self.saves.entry(pc.into()).or_default() += 1;
        self.saved_at = now.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
        true
    }

    pub fn meets(&self, theirs: &Self) -> Meeting {
        // What was saved in one and is missing in the other.
        let is_ahead = |one: &Self, other: &Self| {
            one.saves.iter().any(|(pc, count)| *count > other.saves.get(pc).copied().unwrap_or_default())
        };
        match (is_ahead(self, theirs), is_ahead(theirs, self)) {
            (false, false) => Meeting::Same,
            (true, false) => Meeting::Ours,
            (false, true) => Meeting::Theirs,
            // Two PCs that made the same change have nothing to keep.
            (true, true) if self.settings == theirs.settings => Meeting::Both { ours_is_newer: true },
            (true, true) => Meeting::Both { ours_is_newer: self.saved_at >= theirs.saved_at },
        }
    }

    /// From now on this version knows the other one, so it counts as the later one everywhere.
    pub fn knows(&mut self, other: &Self) {
        for (pc, count) in &other.saves {
            let own = self.saves.entry(pc.clone()).or_default();
            *own = (*own).max(*count);
        }
    }
}

impl Settings {
    /// Every setting that makes sense on another PC.
    pub fn to_carry(&self) -> Map<String, Value> {
        let Ok(Value::Object(mut fields)) = serde_json::to_value(self) else { return Map::new() };
        fields.retain(|name, _| !STAYS.contains(&name.as_str()));
        fields
    }

    /// Uses settings of another PC. What belongs to this PC stays, and so does everything `theirs` does not say or
    /// says in a way that cannot be used.
    pub fn carry_in(&mut self, theirs: &Map<String, Value>) {
        let Ok(Value::Object(mut fields)) = serde_json::to_value(&*self) else { return };
        for (name, value) in theirs {
            if !STAYS.contains(&name.as_str()) && is_usable(name, value) {
                fields.insert(name.clone(), value.clone());
            }
        }
        // Every field was looked at alone, so this works. If not, nothing changes.
        if let Some(new) = Self::from_fields(fields) {
            *self = new;
        }
    }

    /// Reads an exported file. `None` when it is no list of settings at all.
    pub fn exported(text: &[u8]) -> Option<Map<String, Value>> {
        let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
        let mut fields: Map<String, Value> = serde_json::from_slice(text).ok()?;
        // The file from a shared folder can be brought in as well.
        if let (true, Some(Value::Object(inside))) = (fields.contains_key("saves"), fields.get("settings")) {
            fields = inside.clone();
        }
        let known = Self::default().to_carry();
        fields.keys().any(|name| known.contains_key(name)).then_some(fields)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/carried.rs"]
mod tests;
