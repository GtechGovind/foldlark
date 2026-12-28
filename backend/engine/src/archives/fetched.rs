//! Files that were taken out of an archive for a while: to open, preview, copy or drag them.
//!
//! They lie in the app's own folder, and are removed a day later.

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

use super::{Archives, Place, Version, contents::split, lock};

/// Another app may still use such a file, but hardly on the next day.
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// Where each entry is now.
#[derive(Default)]
pub struct Fetched {
    files: HashMap<Wanted, PathBuf>,
    /// Old files were looked for since the app started.
    is_clean: bool,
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
            let to = self.new_folder()?;
            let question = Question::Unpack {
                archive: place.file.clone(),
                only: Some(names.clone()),
                inside: folder.into(),
                to: to.clone(),
                password: self.password(&place.file),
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

    fn new_folder(&self) -> Result<PathBuf, &'static str> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let all = self.0.data.join("files");
        if !std::mem::replace(&mut lock(&self.0.fetched).is_clean, true) {
            remove_old(&all);
        }
        let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
        let name = format!("{started:x}-{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = all.join(name);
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

fn remove_old(all: &Path) {
    for folder in fs::read_dir(all).into_iter().flatten().flatten() {
        let age = folder.metadata().and_then(|data| data.modified()).ok().and_then(|made| made.elapsed().ok());
        if age.is_some_and(|age| age > KEEP) {
            // One that is still in use stays until the next time.
            let _ = fs::remove_dir_all(folder.path());
        }
    }
}
