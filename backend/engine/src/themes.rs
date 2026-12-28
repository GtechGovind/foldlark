//! The user's theme files: a folder of them, and the one in use, followed while it is edited.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::{
    logs::{Job, events::THEME_CHANGE},
    settings::{ThemeError, ThemeFile},
};
use backend_system::folders::{Notice, Woken};

use crate::{Running, Shared};

const ENDING: &str = "json";
/// An editor writes in steps. After a rest this short the file is whole.
const REST: Duration = Duration::from_millis(60);
/// More than anyone can choose from in a list.
const MOST: usize = 200;

/// The folder with theme files.
#[derive(Clone)]
pub struct Themes(Shared);

/// A theme to choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The name of its file, which the settings keep.
    pub file: String,
    pub name: String,
}

/// What happened to the theme in use. An error is a short fixed reason, and the colours before stay.
pub type ThemeNews = Result<ThemeFile, &'static str>;

impl Themes {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self(shared.clone())
    }

    fn folder(&self) -> PathBuf {
        self.0.data.join("themes")
    }

    /// Every theme that can be read, by name. Sends one list.
    pub fn list(&self) -> io::Result<Running<Vec<Listed>>> {
        let folder = self.folder();
        Running::start("themes", move |events, _| {
            let mut all = Vec::new();
            // Without the folder there are none.
            for entry in fs::read_dir(folder).into_iter().flatten().flatten().take(MOST) {
                let file = entry.file_name().to_string_lossy().into_owned();
                if let (true, Ok(theme)) = (is_theme(&file), read(&entry.path())) {
                    let name = if theme.name.trim().is_empty() { file.clone() } else { theme.name };
                    all.push(Listed { file, name });
                }
            }
            all.sort_by_key(|theme| (theme.name.to_lowercase(), theme.file.clone()));
            events.send(all);
        })
    }

    /// Saves a new theme under a free name. Sends the name of its file, or a short reason.
    pub fn save_new(&self, theme: ThemeFile) -> io::Result<Running<Result<String, &'static str>>> {
        let folder = self.folder();
        Running::start("new theme", move |events, _| {
            events.send(save_new(&folder, &theme).map_err(|_| "theme_not_saved"));
        })
    }

    /// The path of a theme file, to edit it. `None` for a name that is no plain file name.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        is_theme(file).then(|| self.folder().join(file))
    }

    /// Reads a theme now and again after every change of its file, until the job is dropped.
    pub fn follow(&self, file: String) -> io::Result<Running<ThemeNews>> {
        let folder = self.folder();
        Running::start("theme", move |events, cancel| {
            // The name may come from another PC, or from anywhere by hand.
            if !is_theme(&file) {
                events.send(Err("not_found"));
                return;
            }
            let path = folder.join(file);
            // Before reading, so that no change in between is missed.
            let notice = Notice::of_files(&folder);
            let mut shown = None;
            let mut edited: Option<Instant> = Some(Instant::now());
            loop {
                if edited.is_some_and(|at| at.elapsed() >= REST) || shown.is_none() {
                    edited = None;
                    let now = read(&path);
                    if shown.as_ref() != Some(&now) {
                        let job = Job::start(THEME_CHANGE);
                        match &now {
                            Ok(_) => job.done(None),
                            Err(code) => job.failed(code),
                        }
                        if !events.send(now.clone()) {
                            return;
                        }
                        shown = Some(now);
                    }
                }
                let (Ok(notice), Ok(stop)) = (&notice, cancel.signal()) else { return };
                match notice.wait(&stop, edited.map(|at| REST.saturating_sub(at.elapsed()))) {
                    Woken::Stopped => return,
                    Woken::Changed => edited = Some(Instant::now()),
                    Woken::Quiet => {}
                }
            }
        })
    }
}

/// One plain file name, so that a settings file cannot lead out of the folder.
fn is_theme(file: &str) -> bool {
    let path = Path::new(file);
    path.file_name().is_some_and(|name| name == file)
        && !file.contains([':', '/', '\\'])
        && path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

fn read(path: &Path) -> ThemeNews {
    let text = fs::read(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => "not_found",
        _ => ThemeError::Broken.code(),
    })?;
    ThemeFile::read(&text).map_err(ThemeError::code)
}

fn save_new(folder: &Path, theme: &ThemeFile) -> io::Result<String> {
    fs::create_dir_all(folder)?;
    for number in 1.. {
        let mut theme = theme.clone();
        let file = if number == 1 { format!("theme.{ENDING}") } else { format!("theme-{number}.{ENDING}") };
        if number > 1 {
            theme.name = format!("{} {number}", theme.name);
        }
        let made = fs::File::create_new(folder.join(&file));
        match made {
            Ok(mut new) => return io::Write::write_all(&mut new, theme.write().as_bytes()).map(|()| file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
#[path = "../tests/unit/themes.rs"]
mod tests;
