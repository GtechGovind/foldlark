//! Reads and saves the settings file without ever losing it.

use serde::Deserialize;
use serde_json::{Map, Value};

use super::Settings;
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

/// Why the settings file could not be read or saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsError {
    /// The text is not valid settings.
    Broken,
    /// Some values are not valid. The others are in use.
    PartlyBroken,
    ReadOnly,
    AccessDenied,
    DiskFull,
    Failed,
}

impl SettingsError {
    /// A short fixed reason, for logs and for the frontend to turn into words.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Broken => "broken",
            Self::PartlyBroken => "partly_broken",
            Self::ReadOnly => "read_only",
            Self::AccessDenied => "access_denied",
            Self::DiskFull => "disk_full",
            Self::Failed => "failed",
        }
    }
}

impl From<io::Error> for SettingsError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::PermissionDenied => Self::AccessDenied,
            ErrorKind::StorageFull => Self::DiskFull,
            _ => Self::Failed,
        }
    }
}

/// The settings in use and the file they live in.
#[derive(Debug)]
pub struct SettingsFile {
    path: PathBuf,
    settings: Settings,
    /// What the file held when we last read or wrote it, if ever. Tells an edit by hand from our own save.
    known: Option<Vec<u8>>,
}

impl SettingsFile {
    /// Reads the file at `path`. Always gives settings: the defaults when the file is missing or cannot be used.
    ///
    /// The second value is what to tell the user. A broken file has then been moved to `<name>.broken-1` or the next
    /// free number. When only some values are wrong, as after an update or from another PC, the others count.
    pub fn open(path: &Path) -> (Self, Option<SettingsError>) {
        let mut file = Self { path: path.to_owned(), settings: Settings::default(), known: None };
        let problem = match file.reload() {
            Ok(_) => None,
            Err(SettingsError::Broken) => {
                let usable = fs::read(path).ok().and_then(|text| usable_fields(&text));
                let problem = if usable.is_some() { SettingsError::PartlyBroken } else { SettingsError::Broken };
                file.settings = usable.unwrap_or_default();
                Some(file.move_aside().err().unwrap_or(problem))
            }
            Err(error) => Some(error),
        };
        (file, problem)
    }

    /// The settings in use.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Takes over edits made by hand. True when the settings are different now.
    ///
    /// A broken edit changes nothing, so a half-finished edit does not reset the app.
    pub fn reload(&mut self) -> Result<bool, SettingsError> {
        let text = match fs::read(&self.path) {
            Ok(text) => text,
            // Deleted or never made: keep what is in use. The next save makes the file.
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        if self.known.as_ref() == Some(&text) {
            return Ok(false);
        }
        let fields = serde_json::from_slice(json(&text)).map_err(|_| SettingsError::Broken)?;
        let settings = Settings::from_fields(fields).ok_or(SettingsError::Broken)?;
        let changed = settings != self.settings;
        self.settings = settings;
        self.known = Some(text);
        Ok(changed)
    }

    /// Changes the settings and saves them.
    ///
    /// `Broken` means it was saved, but an edit by hand could not be read and was put aside. Tell the user.
    /// On any other error the change is still in use until the app closes, and the next change tries to save again.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), SettingsError> {
        // Someone may have edited the file a moment ago. Their other fields must not be lost.
        let read = self.reload();
        change(&mut self.settings);
        match read {
            Err(SettingsError::Broken) => {
                self.move_aside()?;
                self.save()?;
                Err(SettingsError::Broken)
            }
            // A file we cannot read may hold settings we do not know, so it is not replaced.
            Err(error) => Err(error),
            Ok(_) => self.save(),
        }
    }

    fn save(&mut self) -> Result<(), SettingsError> {
        if fs::metadata(&self.path).is_ok_and(|file| file.permissions().readonly()) {
            return Err(SettingsError::ReadOnly);
        }
        let mut text = serde_json::to_vec_pretty(&self.settings).map_err(|_| SettingsError::Failed)?;
        text.push(b'\n');
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.beside(".new");
        let mut file = File::create(&new)?;
        file.write_all(&text)?;
        // Without this, a power cut could leave the new name with empty content.
        file.sync_all()?;
        drop(file);
        fs::rename(&new, &self.path)?;
        self.known = Some(text);
        Ok(())
    }

    /// Keeps a broken file under another name, so nothing typed by hand is lost.
    fn move_aside(&self) -> Result<(), SettingsError> {
        let mut number = 1;
        loop {
            let copy = self.beside(&format!(".broken-{number}"));
            if !copy.try_exists()? {
                return Ok(fs::rename(&self.path, copy)?);
            }
            number += 1;
        }
    }

    fn beside(&self, ending: &str) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(ending);
        name.into()
    }
}

/// Some editors put a byte-order mark first.
fn json(text: &[u8]) -> &[u8] {
    text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text)
}

impl Settings {
    /// `None` when a value cannot be read. The only reader: each further one adds 80 KB to the app.
    pub fn from_fields(fields: Map<String, Value>) -> Option<Self> {
        Self::deserialize(Value::Object(fields)).ok()
    }
}

/// Whether a setting can have this value. Names of other versions can have any.
pub(super) fn is_usable(name: &str, value: &Value) -> bool {
    let alone = Map::from_iter([(name.to_owned(), value.clone())]);
    Settings::from_fields(alone).is_some()
}

/// The settings with every value that can be read. `None` when it is no list of settings at all.
fn usable_fields(text: &[u8]) -> Option<Settings> {
    let fields: Map<String, Value> = serde_json::from_slice(json(text)).ok()?;
    let mut usable = fields;
    usable.retain(|name, value| is_usable(name, value));
    Settings::from_fields(usable)
}
