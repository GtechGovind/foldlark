//! The settings file, kept in memory and followed when it is edited by hand.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, SystemTime},
};

use backend_core::settings::{Settings, SettingsError, SettingsFile};

use crate::{Running, Shared};

/// How often we look at the file's date. It costs a few millionths of a second.
const CHECK: Duration = Duration::from_millis(500);

/// The user's settings. Small enough to read at start, before the first frame.
#[derive(Clone)]
pub struct SettingsStore {
    /// A copy that is never locked during disk work, so the window can read it at any time.
    current: Arc<Mutex<Settings>>,
    file: Arc<Mutex<SettingsFile>>,
    path: Arc<Path>,
    shared: Shared,
    /// How the file looked when we read it.
    opened: Option<(SystemTime, u64)>,
    problem: Option<&'static str>,
}

/// Something the user should see or be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsNews {
    /// Someone edited the file. The new settings are in use.
    Changed,
    /// The edit cannot be used, with a short reason. The settings stay as they were.
    NotUsed(&'static str),
    /// The database was damaged. It was kept as a copy and a new one was made.
    DatabaseReplaced,
}

impl SettingsStore {
    pub(crate) fn new(shared: &Shared) -> Self {
        let path = shared.data.join("settings.json");
        // Before reading, so that an edit in between is not missed.
        let opened = stamp(&path);
        let (file, problem) = SettingsFile::open(&path);
        Self {
            current: Arc::new(Mutex::new(file.settings().clone())),
            file: Arc::new(Mutex::new(file)),
            path: path.into(),
            shared: shared.clone(),
            opened,
            problem: problem.map(|problem| problem.code()),
        }
    }

    /// Reads a value from the current settings.
    pub fn read<T>(&self, read: impl FnOnce(&Settings) -> T) -> T {
        read(&lock(&self.current))
    }

    /// Changes and saves the settings. On an error the change still counts until the app closes.
    ///
    /// Waits for the disk. The window uses [`Self::change_later`].
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<(), SettingsError> {
        let mut file = lock(&self.file);
        let result = file.change(change);
        lock(&self.current).clone_from(file.settings());
        result
    }

    /// Like [`Self::change`], on a thread of its own. Sends a short reason when it could not be saved.
    ///
    /// Dropping the job does not stop it, so no change is lost.
    pub fn change_later(
        &self,
        change: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> io::Result<Running<&'static str>> {
        let store = self.clone();
        Running::start("save settings", move |events, _| {
            if let Err(error) = store.change(change) {
                events.send(error.code());
            }
        })
    }

    /// Reads the file again after someone edited it. True when something changed.
    pub fn reload(&self) -> Result<bool, SettingsError> {
        let mut file = lock(&self.file);
        let changed = file.reload();
        lock(&self.current).clone_from(file.settings());
        changed
    }

    /// Follows edits by hand, until the job is dropped.
    pub fn watch(&self) -> io::Result<Running<SettingsNews>> {
        let store = self.clone();
        Running::start("settings", move |events, cancel| {
            let (mut last, mut is_new) = (store.opened, false);
            while !cancel.is_stopped() {
                if store.shared.take_damaged_copy().is_some() {
                    events.send(SettingsNews::DatabaseReplaced);
                }
                let now = stamp(&store.path);
                // An editor writes in steps, so the file must rest for one round.
                if now != last {
                    (last, is_new) = (now, true);
                } else if std::mem::take(&mut is_new) {
                    match store.reload() {
                        Ok(false) => {}
                        Ok(true) => _ = events.send(SettingsNews::Changed),
                        Err(error) => _ = events.send(SettingsNews::NotUsed(error.code())),
                    }
                }
                thread::sleep(CHECK);
            }
        })
    }

    /// The file to edit by hand, made first when there is none. Sends its path, or a short reason.
    pub fn file_to_edit(&self) -> io::Result<Running<Result<PathBuf, &'static str>>> {
        let store = self.clone();
        Running::start("settings file", move |events, _| {
            let made = if store.path.exists() { Ok(()) } else { store.change(|_| {}) };
            events.send(made.map(|()| store.path.to_path_buf()).map_err(|error| error.code()));
        })
    }

    /// Why the file could not be used at start, to tell the user.
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }
}

/// Changes whenever the file does. `None` when there is no file.
fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let data = fs::metadata(path).ok()?;
    Some((data.modified().ok()?, data.len()))
}

/// A panic in another worker leaves whole settings behind, so carry on.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend_core::settings::Theme;

    /// A store in a folder of its own under the system temp folder, removed at the end.
    struct Data(PathBuf);

    impl Data {
        fn new(test: &str) -> Self {
            let path = std::env::temp_dir().join(format!("settings-test-{test}-{}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn store(&self) -> SettingsStore {
            SettingsStore::new(&Shared::new(&self.0))
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_edit_by_hand_is_followed_and_a_broken_one_is_told() {
        let data = Data::new("edit");
        let store = data.store();
        let watch = store.watch().unwrap();
        // Lets the watch see that there is no file yet.
        thread::sleep(CHECK / 2);
        fs::write(data.0.join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(watch.next_blocking(), Some(SettingsNews::Changed));
        assert_eq!(store.read(|settings| settings.theme), Theme::Dark);
        fs::write(data.0.join("settings.json"), r#"{"theme":"#).unwrap();
        assert_eq!(watch.next_blocking(), Some(SettingsNews::NotUsed("broken")));
        assert_eq!(store.read(|settings| settings.theme), Theme::Dark);
    }

    #[test]
    fn our_own_change_is_saved_and_is_no_news() {
        let data = Data::new("own");
        let store = data.store();
        let saved = store.change_later(|settings| settings.theme = Theme::Light).unwrap();
        assert_eq!(saved.next_blocking(), None);
        assert_eq!(data.store().read(|settings| settings.theme), Theme::Light);
        assert_eq!(store.reload(), Ok(false));
    }

    #[test]
    fn reading_never_waits_for_the_disk() {
        let data = Data::new("wait");
        let store = data.store();
        // As if a save took long.
        let _saving = lock(&store.file);
        assert_eq!(store.read(|settings| settings.theme), Theme::Automatic);
    }

    #[test]
    fn a_change_that_cannot_be_saved_stays_in_use() {
        let data = Data::new("read-only");
        let store = data.store();
        let path = store.file_to_edit().unwrap().next_blocking().unwrap().unwrap();
        let mut access = fs::metadata(&path).unwrap().permissions();
        access.set_readonly(true);
        fs::set_permissions(&path, access.clone()).unwrap();
        let saved = store.change_later(|settings| settings.show_hidden = true).unwrap();
        assert_eq!(saved.next_blocking(), Some("read_only"));
        assert!(store.read(|settings| settings.show_hidden));
        #[expect(clippy::permissions_set_readonly_false, reason = "Windows only, and the file is removed next")]
        access.set_readonly(false);
        fs::set_permissions(&path, access).unwrap();
    }

    #[test]
    fn a_broken_file_is_kept_and_a_damaged_database_is_told_once() {
        let data = Data::new("damaged");
        fs::write(data.0.join("settings.json"), "{").unwrap();
        fs::write(data.0.join("app.db"), "this is not a database, and long enough to look like one").unwrap();
        let store = data.store();
        assert_eq!(store.problem(), Some("broken"));
        assert!(data.0.join("settings.json.broken-1").exists());
        let _ = store.shared.with_store(|_| ());
        let watch = store.watch().unwrap();
        assert_eq!(watch.next_blocking(), Some(SettingsNews::DatabaseReplaced));
        assert!(store.shared.take_damaged_copy().is_none());
    }
}
