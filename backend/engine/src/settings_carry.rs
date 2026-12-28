//! Settings that leave this PC: exported and imported as a file, or kept the same on several PCs through a folder
//! that a cloud drive or another program copies between them.
//!
//! `settings.json` always stays complete, so everything works while the shared folder cannot be reached.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use backend_core::settings::{Carried, Meeting, Seen, Settings, SettingsError};

use super::{REST, SettingsStore, lock, with_changes};
use crate::Running;
use backend_system::folders::Notice;

/// How long to wait before looking for a folder that is away.
const AWAY: Duration = Duration::from_secs(30);

const SHARED_NAME: &str = "foldlark-settings.json";
/// Beside `settings.json`: which PC this is, and the version it last saw.
const SEEN_NAME: &str = "settings-shared.json";

/// What an exchange with the shared folder did here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exchanged {
    /// Settings of another PC are in use now.
    pub changed: bool,
    /// Two PCs changed settings at once. The version that did not win is a copy in the shared folder.
    pub kept_copy: bool,
}

/// Hears when another PC has changed the shared folder.
#[derive(Default)]
pub(super) struct Others {
    folder: Option<PathBuf>,
    /// `None` while the folder is away.
    notice: Option<Notice>,
    /// When to look, and since when we wait for that.
    due: Option<Instant>,
}

impl Others {
    /// Exchanges the settings when it is time to.
    pub(super) fn follow(&mut self, store: &SettingsStore) -> Exchanged {
        let folder = store.shared_folder();
        // At the start, other PCs may have been at work.
        if folder != self.folder {
            *self = Self { due: folder.is_some().then(Instant::now), folder, notice: None };
        }
        let (Some(folder), Some(due)) = (&self.folder, self.due) else { return Exchanged::default() };
        if due > Instant::now() {
            return Exchanged::default();
        }
        if self.notice.is_none() {
            // Before reading, so that no change in between is missed.
            self.notice = Notice::of_files(folder).ok();
        }
        let done = store.exchange();
        // A folder that has gone away would wake us without end.
        self.notice = self.notice.take().filter(|_| done.is_ok());
        self.due = self.notice.is_none().then(|| Instant::now() + AWAY);
        done.unwrap_or_default()
    }

    pub(super) fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub(super) fn rest(&self) -> Option<Duration> {
        self.due.map(|due| due.saturating_duration_since(Instant::now()))
    }

    /// Something in the folder has changed. In a busy folder this comes again and again and must not put it off.
    pub(super) fn heard(&mut self) {
        self.due.get_or_insert_with(|| Instant::now() + REST);
    }
}

impl SettingsStore {
    /// Writes every setting that makes sense on another PC to `file`. Sends one answer.
    pub fn export(&self, file: PathBuf) -> io::Result<Running<Result<(), &'static str>>> {
        let store = self.clone();
        Running::start("export settings", move |events, _| {
            let fields = store.read(Settings::to_carry);
            let text = serde_json::to_vec_pretty(&fields).map_err(|_| SettingsError::Failed);
            events.send(text.and_then(|text| replace(&file, &text)).map_err(|error| error.code()));
        })
    }

    /// Takes over an exported file. Sends one answer. What belongs to this PC stays as it is.
    pub fn import(&self, file: PathBuf) -> io::Result<Running<Result<(), &'static str>>> {
        let store = self.clone();
        Running::start("import settings", move |events, _| {
            let read = fs::read(file).map_err(SettingsError::from);
            let fields = read.and_then(|text| Settings::exported(&text).ok_or(SettingsError::Broken));
            let done = fields.and_then(|fields| store.change(|settings| settings.carry_in(&fields)));
            events.send(done.map_err(|error| error.code()));
        })
    }

    /// Shares the settings through `folder`, or no longer. When there are settings in it already, those are used,
    /// and the ones of this PC are kept as a copy beside them.
    pub fn share(&self, folder: Option<PathBuf>) -> io::Result<Running<Result<Exchanged, &'static str>>> {
        let store = self.clone();
        Running::start("share settings", move |events, _| {
            // The next folder is a new start. The name of this PC stays.
            let forget = || -> Result<(), SettingsError> {
                let _one = lock(&store.exchanging);
                let seen = Seen { pc: store.seen().pc, ..Seen::default() };
                store.remember(&seen)
            };
            let name = folder.map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
            let done = forget().and_then(|()| store.change_here(|settings| settings.shared_folder = name));
            events.send(done.and_then(|()| store.exchange()).map_err(|error| error.code()));
        })
    }

    /// The shared folder, when the user has chosen one.
    pub(super) fn shared_folder(&self) -> Option<PathBuf> {
        self.read(|settings| (!settings.shared_folder.is_empty()).then(|| settings.shared_folder.clone().into()))
    }

    /// Gives our changes to the shared folder and takes the ones of other PCs.
    pub(super) fn exchange(&self) -> Result<Exchanged, SettingsError> {
        let Some(folder) = self.shared_folder() else { return Ok(Exchanged::default()) };
        // One after the other, because each reads what the last one wrote.
        let _one = lock(&self.exchanging);
        let shared = folder.join(SHARED_NAME);
        let mut seen = self.seen();
        let is_new = seen.pc.is_empty() || seen.ours.saves.is_empty();
        if seen.pc.is_empty() {
            seen.pc = new_name();
        }
        let now = self.read(Settings::clone);
        seen.ours.save(&now, &seen.pc, SystemTime::now());
        let theirs = match fs::read(&shared) {
            Ok(text) => match Carried::read(&text) {
                Ok(theirs) => Some(theirs),
                // Cut off by a full disk, or not ours. Nobody can use it, but nothing is thrown away either.
                Err(_) => {
                    keep_copy(&folder, &text)?;
                    None
                }
            },
            // Only a folder that is there may get a new file. Otherwise the drive is just away.
            Err(error) if error.kind() == io::ErrorKind::NotFound && folder.is_dir() => None,
            Err(error) => return Err(error.into()),
        };
        let mut done = Exchanged::default();
        let Some(theirs) = theirs else {
            replace(&shared, &seen.ours.write()?)?;
            self.remember(&seen)?;
            return Ok(done);
        };
        let take_theirs = match seen.ours.meets(&theirs) {
            Meeting::Same => return self.remember(&seen).map(|()| done),
            Meeting::Ours => false,
            Meeting::Theirs => true,
            Meeting::Both { ours_is_newer } => {
                let take = is_new || !ours_is_newer;
                let loser = if take { &seen.ours } else { &theirs };
                if seen.ours.settings != theirs.settings {
                    keep_copy(&folder, &loser.write()?)?;
                    done.kept_copy = true;
                }
                take
            }
        };
        if take_theirs {
            let mut new = theirs.clone();
            // A PC that joins has changed nothing yet. Counting it would look like a change to the others.
            if !is_new {
                new.knows(&seen.ours);
            }
            // Before the settings change, so that a crash in between only repeats this step.
            if new.saves != theirs.saves {
                replace(&shared, &new.write()?)?;
            }
            let mut carried = now.clone();
            carried.carry_in(&new.settings);
            // What the user changed while we were reading stays, and is given to the others next time.
            self.change_here(|settings| *settings = with_changes(&carried, &now, settings))?;
            done.changed = carried != now;
            // As it is in use here, or the difference would look like a change of the user.
            new.settings = carried.to_carry();
            seen.ours = new;
        } else {
            seen.ours.knows(&theirs);
            replace(&shared, &seen.ours.write()?)?;
        }
        self.remember(&seen)?;
        Ok(done)
    }

    fn seen(&self) -> Seen {
        // Without it this PC joins again as a new one, and nothing is lost.
        let text = fs::read(self.shared.data.join(SEEN_NAME)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    fn remember(&self, seen: &Seen) -> Result<(), SettingsError> {
        let text = serde_json::to_vec(seen).map_err(|_| SettingsError::Failed)?;
        fs::create_dir_all(&self.shared.data)?;
        replace(&self.shared.data.join(SEEN_NAME), &text)
    }
}

/// A new file takes the place of the old one in one step, so nobody ever reads half of it.
fn replace(path: &Path, text: &[u8]) -> Result<(), SettingsError> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let write = || {
        let mut file = fs::File::create(&new)?;
        io::Write::write_all(&mut file, text)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&new, path)
    };
    write().map_err(|error| {
        // Whatever is left of it is of no use.
        let _ = fs::remove_file(&new);
        error.into()
    })
}

/// Under the next free name in the shared folder.
fn keep_copy(folder: &Path, text: &[u8]) -> Result<(), SettingsError> {
    let mut number = 1;
    loop {
        let copy = folder.join(format!("foldlark-settings-copy-{number}.json"));
        match fs::File::create_new(copy) {
            Ok(mut file) => return Ok(io::Write::write_all(&mut file, text)?),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error.into()),
        }
    }
}

/// Not the same twice. The standard library starts each of these with random numbers.
fn new_name() -> String {
    use std::hash::{BuildHasher, RandomState};
    format!("{:016x}", RandomState::new().hash_one(SystemTime::now()))
}

#[cfg(test)]
#[path = "../tests/unit/settings_carry.rs"]
mod tests;
