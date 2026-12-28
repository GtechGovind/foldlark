//! Archives that are used like folders.
//!
//! A path may go on inside an archive, as in `C:\old.zip\letters\one.txt`. This part finds the real file in such
//! a path, knows what is inside, and asks the plugin that reads and writes archives.

pub mod contents;
mod fetched;
pub mod names;
mod staging;

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, Once, PoisonError},
    time::{Duration, SystemTime},
};

use backend_core::{
    items::Item,
    logs::{Job, events},
    navigation::is_remote,
};
use backend_system::{folders::long_path, operations::OperationError};
use plugin_api::{
    Plugin, PluginError, Wish,
    archives::{Done, Part, Question},
};

pub use contents::{Amount, Contents};
pub use fetched::Fetch;
pub use names::{is_archive, may_be_inside, stem};
pub use plugin_api::archives::{Format, How, Level, Password};
pub use staging::Staging;

use crate::Shared;
use fetched::Fetched;

/// The plugin says at least once a second that it works. This long means that it hangs.
const SILENCE: Duration = Duration::from_secs(60);
/// The contents of this many archives are kept.
const KEPT: usize = 8;
/// Archives inside archives inside archives. More is not a mistake, but an attack.
const DEEPEST: usize = 8;

pub const CANCELLED: &str = "cancelled";
pub const NEEDS_PASSWORD: &str = "archive_password";
pub const WRONG_PASSWORD: &str = "archive_wrong_password";
pub const TOO_LARGE: &str = "archive_too_large";
pub const READ_ONLY: &str = "archive_read_only";

#[derive(Clone)]
pub struct Archives(Arc<Parts>);

struct Parts {
    plugin: Plugin,
    /// Files taken out for a while, and notes about unfinished work.
    data: PathBuf,
    shared: Shared,
    contents: Mutex<Vec<(Version, Arc<Contents>)>>,
    fetched: Mutex<Fetched>,
    /// What earlier copies of the app took out was looked at.
    is_clean: Once,
    /// Only in memory, until the app closes.
    passwords: Mutex<HashMap<PathBuf, Password>>,
}

/// One archive as it was at one moment.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Version {
    pub file: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

/// Where a path leads that goes into an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The archive on the disk. For one inside another it is a copy.
    pub file: PathBuf,
    /// The archive as the user sees it.
    pub shown: PathBuf,
    /// The rest of the path, with `/`. Empty for the archive itself.
    pub inside: String,
}

impl Place {
    /// It lies in another archive, so changing the copy would change nothing.
    pub fn is_nested(&self) -> bool {
        self.file != self.shown
    }
}

/// What the window must know about a folder that is in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InArchive {
    pub archive: PathBuf,
    /// The folder on the disk that holds it. For an archive in another one, the folder that holds the outer one.
    pub beside: PathBuf,
    pub can_change: bool,
}

impl Archives {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self(Arc::new(Parts {
            plugin: Plugin::new("archives", &shared.data),
            data: shared.data.join("archives"),
            shared: shared.clone(),
            contents: Mutex::default(),
            fetched: Mutex::default(),
            is_clean: Once::new(),
            passwords: Mutex::default(),
        }))
    }

    /// The archive on the disk that `path` leads to or into, and the rest of the path.
    pub fn split(&self, path: &Path) -> Option<Place> {
        if !may_be_inside(path) {
            return None;
        }
        // From the top, because only the first one can be a real file.
        let above: Vec<_> = path.ancestors().collect();
        let file = above.into_iter().rev().find(|part| {
            is_archive(part)
                && long_path(part).and_then(|part| Ok(fs::metadata(part)?)).is_ok_and(|data| data.is_file())
        })?;
        let rest = path.strip_prefix(file).ok()?;
        let inside = rest.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/");
        Some(Place { file: file.into(), shown: file.into(), inside })
    }

    /// Whether `path` is something in an archive, and not the archive itself.
    pub fn is_inside(&self, path: &Path) -> bool {
        self.split(path).is_some_and(|place| !place.inside.is_empty())
    }

    /// Why other programs cannot open `path`: it is on a server or in an archive.
    pub(crate) fn why_closed(&self, path: &Path) -> Option<&'static str> {
        if is_remote(path) {
            return Some("not_local");
        }
        self.is_inside(path).then_some("in_archive")
    }

    /// Like [`Self::split`], but goes on into archives that are in archives. With `enter`, also when `path` is one.
    pub fn locate(&self, path: &Path, enter: bool, stopped: &dyn Fn() -> bool) -> Result<Place, &'static str> {
        let mut place = self.split(path).ok_or("not_found")?;
        for _ in 0..DEEPEST {
            let Some(end) = names::next_archive(&place.inside, enter) else { return Ok(place) };
            let contents = self.contents(&place.file, stopped)?;
            // A folder may be called like an archive.
            let mut end = Some(end);
            while let Some(at) = end
                && !contents.is_file(&place.inside[..at])
            {
                end = names::next_archive(&place.inside[at..], enter).map(|more| at + more);
            }
            let Some(end) = end else { return Ok(place) };
            let inner = place.inside[..end].to_owned();
            let rest = place.inside[end..].trim_start_matches('/').to_owned();
            let file = self.fetch_one(&place, &inner, false, stopped)?;
            place = Place { file, shown: names::join(&place.shown, &inner), inside: rest };
        }
        Err("archive_too_deep")
    }

    /// The items of a folder in an archive.
    pub fn list(&self, folder: &Path, stopped: &dyn Fn() -> bool) -> Result<(Vec<Item>, InArchive), &'static str> {
        let place = self.locate(folder, true, stopped)?;
        let contents = self.contents(&place.file, stopped)?;
        let items = contents.children(&place.inside).ok_or("not_found")?.to_vec();
        let can_change = contents.can_change && !place.is_nested();
        let beside = self.split(folder).and_then(|place| Some(place.file.parent()?.to_owned())).ok_or("not_found")?;
        Ok((items, InArchive { archive: place.shown, beside, can_change }))
    }

    /// Whether `path` is an archive or a folder in one.
    pub fn is_folder(&self, path: &Path, stopped: &dyn Fn() -> bool) -> bool {
        self.split(path).is_some_and(|place| place.inside.is_empty()) || self.list(path, stopped).is_ok()
    }

    /// What is in the archive `file`. Kept until the file changes.
    pub fn contents(&self, file: &Path, stopped: &dyn Fn() -> bool) -> Result<Arc<Contents>, &'static str> {
        let version = Version::of(file)?;
        let known = lock(&self.0.contents).iter().find(|(known, _)| *known == version).map(|(_, found)| found.clone());
        if let Some(known) = known {
            return Ok(known);
        }
        let mut contents = Contents::default();
        let mut problem = Ok(());
        let done = self.logged(events::ARCHIVE_LIST, |archives| {
            let question = Question::List { archive: file.into() };
            archives.call(&question, &|| Wish::stop_if(stopped()), &mut |part| {
                if let Part::Entries(entries) = part {
                    problem = problem.and_then(|()| contents.add(entries));
                }
            })
        })?;
        problem?;
        contents.finish(done);
        let contents = Arc::new(contents);
        let mut kept = lock(&self.0.contents);
        kept.retain(|(known, _)| known.file != version.file);
        kept.truncate(KEPT - 1);
        kept.insert(0, (version, contents.clone()));
        Ok(contents)
    }

    /// Asks the plugin. Only from a worker thread.
    pub fn call(
        &self,
        question: &Question,
        wish: &dyn Fn() -> Wish,
        on_part: &mut dyn FnMut(Part),
    ) -> Result<Done, &'static str> {
        self.0.plugin.call_resting(question, SILENCE, wish, on_part).map_err(|error| match error {
            _ if wish() == Wish::Stop => CANCELLED,
            PluginError::Failed(code) => names::known_code(&code),
            other => other.code(),
        })
    }

    /// Writes the start and the end of `work` to the log.
    pub fn logged<T>(
        &self,
        event: &'static str,
        work: impl FnOnce(&Self) -> Result<T, &'static str>,
    ) -> Result<T, &'static str> {
        let job = Job::start(event);
        let result = work(self);
        match &result {
            Ok(_) => job.done(None),
            // The log notes by itself that it was not finished.
            Err(CANCELLED) => drop(job),
            Err(code) => job.failed(code),
        }
        result
    }

    pub fn password(&self, file: &Path) -> Option<Password> {
        lock(&self.0.passwords).get(file).cloned()
    }

    /// Remembers it until the app closes, or forgets it.
    pub fn set_password(&self, file: &Path, password: Option<Password>) {
        let mut passwords = lock(&self.0.passwords);
        match password {
            Some(password) => _ = passwords.insert(file.into(), password),
            None => _ = passwords.remove(file),
        }
    }
}

impl Version {
    pub fn of(file: &Path) -> Result<Self, &'static str> {
        let read = || -> io::Result<_> { fs::metadata(long_path(file).map_err(|_| io::ErrorKind::InvalidInput)?) };
        let data = read().map_err(|error| OperationError::from(error).code())?;
        Ok(Self { file: file.into(), size: data.len(), modified: data.modified().ok() })
    }
}

/// A panic elsewhere does not make what is kept here wrong.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
