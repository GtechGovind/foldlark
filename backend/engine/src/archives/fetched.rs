//! Files that were taken out of an archive for a while: to open, preview, copy or drag them.
//!
//! They lie in the app's own folder, and are removed a day later. Those from an archive with a password go as soon as
//! the last window closes.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use backend_core::logs::events;
use backend_system::operations::OperationError;
use plugin_api::{
    Wish,
    archives::{Part, Question},
};

use super::{Archives, Parts, Place, Version, contents::split, lock};

const OPEN: &str = "files";
/// From an archive with a password.
const LOCKED: &str = "locked";
/// Another app may still use such a file, but hardly on the next day.
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// Where each entry is now.
#[derive(Default)]
pub struct Fetched {
    files: HashMap<Wanted, PathBuf>,
    /// Our folders with files from archives with a password.
    locked: Vec<PathBuf>,
}

/// An entry of an archive.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Wanted {
    archive: Version,
    name: String,
    read_only: bool,
}

/// How entries are taken out.
#[derive(Clone, Copy, Default)]
pub struct Fetch {
    /// For opening in another app. Changes would be lost, and this way that app says so.
    pub read_only: bool,
    /// The user knows that it becomes very large.
    pub allow_large: bool,
}

impl Archives {
    /// Takes entries of one archive out and returns where each one is, or why not all of them can be there.
    pub fn fetch(
        &self,
        place: &Place,
        names: &[String],
        how: Fetch,
        wish: &dyn Fn() -> Wish,
        on_part: &mut dyn FnMut(Part),
    ) -> Result<Vec<PathBuf>, &'static str> {
        let archive = Version::of(&place.file)?;
        let wanted = |name: &String| Wanted { archive: archive.clone(), name: name.clone(), read_only: how.read_only };
        let known =
            |name: &String| lock(&self.0.fetched).files.get(&wanted(name)).filter(|path| path.exists()).cloned();
        let mut missing: HashMap<&str, Vec<String>> = HashMap::new();
        for name in names.iter().filter(|name| known(name).is_none()) {
            missing.entry(split(name).0).or_default().push(name.clone());
        }
        for (folder, names) in missing {
            let password = self.password(&place.file);
            // An archive inside a locked one lies there too.
            let is_locked = password.is_some() || place.file.starts_with(self.0.data.join(LOCKED));
            let to = self.new_folder(is_locked)?;
            let question = Question::Unpack {
                archive: place.file.clone(),
                only: Some(names.clone()),
                inside: folder.into(),
                to: to.clone(),
                password,
                allow_large: how.allow_large,
            };
            let mut left_out = None;
            let done = self.logged(events::ARCHIVE_EXTRACT, |archives| {
                archives.call(&question, wish, &mut |part| {
                    if let Part::LeftOut { code, .. } = &part {
                        left_out.get_or_insert(super::names::known_code(code));
                    }
                    on_part(part);
                })
            });
            // Half a folder must not pass for the whole one.
            if let Err(code) = done.and_then(|_| left_out.map_or(Ok(()), Err)) {
                let _ = fs::remove_dir_all(to);
                return Err(code);
            }
            if how.read_only {
                names.iter().for_each(|name| protect(&to.join(split(name).1)));
            }
            let mut fetched = lock(&self.0.fetched);
            for name in names {
                fetched.files.insert(wanted(&name), to.join(split(&name).1));
            }
        }
        names.iter().map(|name| known(name).ok_or("not_found")).collect()
    }

    pub fn fetch_one(
        &self,
        place: &Place,
        name: &str,
        read_only: bool,
        stopped: &dyn Fn() -> bool,
    ) -> Result<PathBuf, &'static str> {
        let how = Fetch { read_only, allow_large: false };
        self.fetch(place, &[name.into()], how, &|| Wish::stop_if(stopped()), &mut |_| {})
            .map(|mut files| files.swap_remove(0))
    }

    /// Removes what earlier copies of the app took out, once after the start.
    pub fn clean_up(&self) {
        let Parts { data, shared, is_clean, .. } = &*self.0;
        is_clean.call_once(|| {
            shared.when_alone(|| {
                remove_old(&data.join(LOCKED), Duration::ZERO);
                remove_old(&data.join(OPEN), KEEP);
            });
        });
    }

    /// Removes what was taken out of archives with a password. One that another app has open stays until the next
    /// start.
    pub fn lock_up(&self) {
        let folders = std::mem::take(&mut lock(&self.0.fetched).locked);
        let is_left = |folder: &PathBuf| fs::remove_dir_all(folder).is_err() && folder.exists();
        let left = folders.into_iter().filter(is_left).collect::<Vec<_>>();
        lock(&self.0.fetched).locked.extend(left);
    }

    fn new_folder(&self, is_locked: bool) -> Result<PathBuf, &'static str> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        self.clean_up();
        let all = self.0.data.join(if is_locked { LOCKED } else { OPEN });
        let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
        let name = format!("{started:x}-{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = all.join(name);
        if is_locked {
            lock(&self.0.fetched).locked.push(folder.clone());
        }
        fs::create_dir_all(&folder).map_err(|error| OperationError::from(error).code())?;
        Ok(folder)
    }
}

/// Tells other apps not to save here. When it fails, the file opens as usual.
fn protect(file: &Path) {
    if let Some(data) = fs::metadata(file).ok().filter(fs::Metadata::is_file) {
        let mut permissions = data.permissions();
        permissions.set_readonly(true);
        let _ = fs::set_permissions(file, permissions);
    }
}

fn remove_old(all: &Path, keep: Duration) {
    for folder in fs::read_dir(all).into_iter().flatten().flatten() {
        let age = folder.metadata().and_then(|data| data.modified()).ok().and_then(|made| made.elapsed().ok());
        if keep.is_zero() || age.is_some_and(|age| age > keep) {
            // One that is still in use stays until the next time.
            let _ = fs::remove_dir_all(folder.path());
        }
    }
}
