//! How files differ from the last commit of the Git repository around them.
//!
//! A plugin compares. Without it, or without a repository, there is simply nothing to show.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use backend_core::logs::{Job, events};
use backend_system::{
    folders::{Notice, Woken},
    signal::Signal,
};
use plugin_api::{
    Plugin, PluginError,
    git::{Answer, NO_REPOSITORY, Part, Question},
};

pub use plugin_api::git::State;

use crate::{Cancel, Events, Running};

/// The plugin says twice a second that it works. This long means that it hangs.
const SILENCE: Duration = Duration::from_secs(30);
/// Git and other programs change many files at once. This long after the first one, most are done.
const SETTLE: Duration = Duration::from_millis(300);
/// Looking again may take one part in this many of the time, because a build changes files without end.
const SHARE: u32 = 10;
/// Folders are shown at most this often while they are being compared.
const SHOW_EVERY: Duration = Duration::from_millis(100);

/// Asks the plugin `git`.
#[derive(Clone)]
pub struct Git(Arc<Plugin>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitEvent {
    /// The folder belongs to no repository.
    None,
    /// What is known so far. Each one replaces the one before.
    Found(Found),
    /// There is a repository, but it cannot be read.
    Unreadable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// `None` when a single commit is checked out instead.
    pub branch: Option<String>,
    /// The start of its name. `None` before the first commit.
    pub commit: Option<String>,
    /// Items by name. One that is as in the last commit is not here.
    pub states: Arc<HashMap<String, State>>,
    /// Files that were here in the last commit and are not any more.
    pub gone: u32,
    /// Nothing of this can change any more, until something in the repository does.
    pub is_complete: bool,
}

impl Git {
    pub(crate) fn new(data: &Path) -> Self {
        Self::with_plugin(Plugin::new("git", data))
    }

    pub(crate) fn with_plugin(plugin: Plugin) -> Self {
        Self(Arc::new(plugin))
    }

    /// Sends the states of everything directly inside `folder`, and again after changes, until the job is dropped.
    pub fn watch(&self, folder: PathBuf) -> io::Result<Running<GitEvent>> {
        let git = self.clone();
        Running::start("git", move |events, cancel| {
            if let Ok(stop) = cancel.signal() {
                git.follow(&folder, events, cancel, &stop);
            }
        })
    }

    fn follow(&self, folder: &Path, events: &Events<GitEvent>, cancel: &Cancel, stop: &Signal) {
        // The real path, as the plugin sees it too. A folder that is gone needs no states.
        let Ok(folder) = fs::canonicalize(folder) else { return };
        let mut is_first = true;
        loop {
            // All of them are heard before the look, so no change is missed.
            let root = folder.ancestors().find(|above| above.join(".git").exists());
            let mut notices: Vec<_> = match root {
                Some(root) => Notice::of_everything(root).ok().into_iter().collect(),
                // Somebody may make a repository right here.
                None => Notice::of_folders(&folder).ok().into_iter().collect(),
            };
            let mut began = Instant::now();
            let event = match root {
                Some(root) => {
                    let mut heard = None;
                    let event = self.compare(&folder, is_first, events, cancel, &mut heard);
                    // Starting the plugin is no work that would come again.
                    began = heard.as_ref().map_or(began, |(_, at)| *at);
                    // A second working folder has Git's own files elsewhere.
                    let elsewhere = heard.map(|(kept_in, _)| kept_in).filter(|kept_in| !kept_in.starts_with(root));
                    notices.extend(elsewhere.and_then(|kept_in| Notice::of_files(&kept_in).ok()));
                    event
                }
                None => Some(GitEvent::None),
            };
            let Some(event) = event else { return };
            if !events.send(event) {
                return;
            }
            is_first = false;
            let rest = SETTLE.max(began.elapsed() * (SHARE - 1));
            if notices.is_empty() || !wait(&notices, stop, rest) {
                return;
            }
        }
    }

    /// `None` when it was stopped. `heard` gets where Git keeps its files, and when the plugin said so.
    fn compare(
        &self,
        folder: &Path,
        is_first: bool,
        events: &Events<GitEvent>,
        cancel: &Cancel,
        heard: &mut Option<(PathBuf, Instant)>,
    ) -> Option<GitEvent> {
        let mut job = Some(Job::start(events::GIT_STATUS));
        let mut found = Found::default();
        let mut shown = Instant::now();
        let mut has_files = false;
        let mut take = |part| {
            match part {
                Part::Head(head) => {
                    (found.branch, found.commit) = (head.branch, head.commit);
                    *heard = Some((head.kept_in, Instant::now()));
                }
                Part::States(states) => Arc::make_mut(&mut found.states).extend(states),
                Part::FilesDone => {
                    has_files = true;
                    if let Some(job) = job.take() {
                        job.done(Some(found.states.len() as u64));
                    }
                }
                Part::Busy => return,
            }
            // Later looks replace the whole picture at once, so that no mark goes and comes back.
            if is_first && (!has_files || shown.elapsed() >= SHOW_EVERY) {
                events.send(GitEvent::Found(found.clone()));
                shown = Instant::now();
            }
        };
        let question = Question::Status { folder: folder.into() };
        let answer = self.0.call(&question, SILENCE, &|| cancel.is_stopped(), &mut take);
        if let (Some(job), Err(error)) = (job, &answer)
            && *error != PluginError::Stopped
        {
            job.failed(error.code());
        }
        match answer {
            Ok(Answer::Status { gone }) => Some(GitEvent::Found(Found { gone, is_complete: true, ..found })),
            Err(PluginError::Stopped) => None,
            Err(PluginError::Failed(code)) if code == NO_REPOSITORY => Some(GitEvent::None),
            // Nothing is wrong with the repository when our own program is not there.
            Err(PluginError::Missing) => Some(GitEvent::None),
            _ => Some(GitEvent::Unreadable),
        }
    }

    /// Those of `paths` that Git ignores. Without an answer it is none, because hiding a file is worse than showing
    /// one too many.
    pub(crate) fn ignored(&self, paths: Vec<PathBuf>, cancel: &Cancel) -> HashSet<PathBuf> {
        if paths.is_empty() {
            return HashSet::new();
        }
        let question = Question::Ignored { paths };
        let answer = self.0.call(&question, SILENCE, &|| cancel.is_stopped(), &mut |_: Part| {});
        let Question::Ignored { paths } = question else { return HashSet::new() };
        match answer {
            Ok(Answer::Ignored(answers)) if answers.len() == paths.len() => {
                paths.into_iter().zip(answers).filter_map(|(path, is_ignored)| is_ignored.then_some(path)).collect()
            }
            _ => HashSet::new(),
        }
    }
}

/// Sleeps until something changed, at least for `rest`. False when it was stopped.
fn wait(notices: &[Notice], stop: &Signal, rest: Duration) -> bool {
    let notices: Vec<_> = notices.iter().collect();
    let started = Instant::now();
    if Notice::wait_for(&notices, stop, None) != Woken::Changed {
        return false;
    }
    // Everything that changes meanwhile is seen by the same new look.
    !stop.wait(rest.saturating_sub(started.elapsed()).max(SETTLE))
}

#[cfg(test)]
#[path = "../tests/unit/git.rs"]
mod tests;
