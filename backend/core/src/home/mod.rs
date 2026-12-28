//! Ranks files, folders and apps from recent use, with one true reason for each.
//!
//! Every suggestion collects points for the facts we know about it:
//!
//! | Fact | Points |
//! |---|---|
//! | Edited | 4, half after 3 days, a third after 6 |
//! | Opened | 3, fading the same way |
//! | Opened on 3 or more of the last 30 days | 0.3 for each day, 10 at most |
//! | Folder: files inside used in the last 7 days | 0.3 for each file, 10 at most |
//! | App: used with the folder of the first suggested file | 4, fading the same way |
//! | Inside a pinned folder | 0.5 |
//! | Used around this time of the day | 0.5 for each day after the first, 3 at most |
//! | On a drive that is connected now | 2 |
//! | In the folder of the last used file, or below it | 1.5, half after 4 hours |
//!
//! The last three fit the moment. They fade slowly and give less than a use of today does, so a clock that
//! changes or a journey moves things a little and never turns the list around.
//!
//! Most points come first. The reason shown is the fact that gave the most points.
//! Equal points: the latest use first, then the name, so the order never changes by itself.
//!
//! "Never suggest" rules remove uses before anything is counted. Pinned items are
//! left out because Home already shows them as pins.

mod never;
mod score;
#[cfg(test)]
#[path = "../../tests/unit/home.rs"]
mod tests;
#[cfg(test)]
#[path = "../../tests/unit/home/never.rs"]
mod tests_never;
mod together;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::SystemTime,
};

use crate::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
};
use never::{Blocked, is_below, path_key};
pub use never::{Never, NeverSuggest};
pub use score::When;
use score::{Clock, Facts};
pub use together::Together;

/// The most suggestions in each list.
pub const MOST_SUGGESTIONS: usize = 12;

/// Uses handled between two looks at `stopped`.
const SMALL_STEP: usize = 1024;

/// One time a file or folder was opened or edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub path: ItemPath,
    pub kind: ItemKind,
    pub action: UseAction,
    pub time: SystemTime,
    /// The id of the app it was opened with, when known.
    pub app: Option<String>,
}

/// What was done with an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseAction {
    Opened,
    Edited,
}

/// An installed app and when Windows last saw it start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppUse {
    pub id: String,
    pub last_used: Option<SystemTime>,
}

/// Everything the ranking knows. Any list may be empty.
pub struct Known<'a> {
    /// Our own history, in any order.
    pub history: &'a [Use],
    /// Windows' recent items. The same use may also be in `history`.
    pub windows_recent: &'a [Use],
    pub pins: &'a [ItemPath],
    pub apps: &'a [AppUse],
    pub never: &'a NeverSuggest,
    /// What is true around the user now. `None` ranks without looking at it.
    pub fits: Option<Fits<'a>>,
    pub now: SystemTime,
    /// Midnight at the start of today, in the user's own time zone.
    pub today_started: SystemTime,
}

/// What makes one moment different from another, besides the time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fits<'a> {
    /// Roots of drives that can be unplugged and are connected now.
    pub devices: &'a [ItemPath],
    /// Folders for everything, such as Downloads. Files in them have nothing to do with each other.
    pub plain: &'a [ItemPath],
}

/// What Home suggests, best first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    pub files: Vec<Suggestion<ItemPath>>,
    pub folders: Vec<Suggestion<ItemPath>>,
    /// Apps by their id.
    pub apps: Vec<Suggestion<String>>,
    /// What can be opened together again.
    pub together: Vec<Together>,
}

/// One suggestion and the strongest cause of its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion<T> {
    pub what: T,
    pub reason: Reason,
}

/// Why something is suggested. The frontend turns it into words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Edited(When),
    Opened(When),
    /// Opened on this many of the last 30 days.
    OpenedOften(u32),
    /// This many files directly inside were used in the last 7 days.
    FilesUsedInside(u32),
    /// The app was used with files in this folder, where the first suggested file is.
    UsedWithThisProject(ItemPath),
    InPinnedFolder,
    /// Used around this time on many days.
    OftenAtThisTime,
    /// In this folder, where the last used file is.
    InThisProject(ItemPath),
    /// On this drive, which was plugged in.
    OnThisDevice(ItemPath),
}

/// Ranks everything in `known`, or returns `None` when stopped.
///
/// `exists` is asked about the best candidates only, and never about anything the
/// user excluded. It should answer false for deleted and moved items.
pub fn rank(known: &Known, exists: &dyn Fn(&Path) -> bool, stopped: &dyn Fn() -> bool) -> Option<Suggestions> {
    let job = Job::start(events::HOME_RANK);
    let clock = Clock::new(known.now, known.today_started);
    let blocked = Blocked::new(known.never);
    let pins: HashSet<String> = known.pins.iter().map(|pin| path_key(pin)).collect();

    // Room for every use at once, because growing step by step handles every path again.
    let mut files = HashMap::with_capacity(known.history.len() + known.windows_recent.len());
    let mut folders = HashMap::new();
    let mut app_uses = Vec::new();
    for (number, one) in known.history.iter().chain(known.windows_recent).enumerate() {
        if number % SMALL_STEP == 0 && stopped() {
            return None;
        }
        let key = path_key(&one.path);
        if blocked.has_item(&key, one.kind) {
            continue;
        }
        if let Some(app) = &one.app {
            app_uses.push((app.to_lowercase(), one));
        }
        let list = if one.kind == ItemKind::File { &mut files } else { &mut folders };
        let facts = list.entry(key).or_insert_with(|| Facts::new(one.path.as_path()));
        match one.action {
            UseAction::Edited => facts.edit(clock.moment(one.time)),
            UseAction::Opened => facts.open(clock.moment(one.time)),
        }
        if known.fits.is_some() {
            facts.use_at(clock.moment(one.time), clock.nearness(one.time));
        }
    }

    count_files_inside(&files, &mut folders, &blocked);
    for (key, facts) in files.iter_mut().chain(&mut folders) {
        facts.in_pinned_folder = pins.iter().any(|pin| is_below(key, pin));
    }

    if let Some(fits) = &known.fits {
        add_moment(fits, &clock, &blocked, &mut files, &mut folders);
    }

    let still_there = |key: &str, path: &Path| !pins.contains(key) && exists(path);
    let files = best(files, &still_there, stopped)?;
    let folders = best(folders, &still_there, stopped)?;
    let project = files
        .first()
        .and_then(|file| file.what.parent())
        .filter(|folder| !blocked.has_item(&path_key(folder), ItemKind::Folder));
    let apps = best(app_facts(known.apps, &app_uses, project, &blocked, &clock), &|_, _| true, stopped)?;

    let together = if known.fits.is_some() { together::find(known, &blocked, exists, stopped)? } else { Vec::new() };

    job.done(u64::try_from(files.len() + folders.len() + apps.len()).ok());
    Some(Suggestions { files, folders, apps, together })
}

/// Lifts what belongs to the current project or to a connected drive.
fn add_moment<'a>(
    fits: &Fits<'a>,
    clock: &Clock,
    blocked: &Blocked,
    files: &mut HashMap<String, Facts<'a, Path>>,
    folders: &mut HashMap<String, Facts<'a, Path>>,
) {
    let devices: Vec<(String, &Path)> = fits.devices.iter().map(|root| (path_key(root), root.as_path())).collect();
    let used = files.iter().filter_map(|(key, file)| Some((file.last_use?, key, file.what)));
    // The name decides between two files of the same second, so the answer is always the same one.
    let last = used.filter(|(time, ..)| clock.is_past(*time)).max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)));
    let project = last.and_then(|(time, key, path)| {
        let (folder, _) = key.rsplit_once('\\')?;
        let is_plain = folder.ends_with(':') || fits.plain.iter().any(|plain| path_key(plain) == folder);
        let is_hidden = blocked.has_item(folder, ItemKind::Folder);
        (!is_plain && !is_hidden).then_some((folder.to_owned(), path.parent()?, clock.moment(time)))
    });
    for (key, facts) in files.iter_mut().chain(folders) {
        if let Some((_, root)) = devices.iter().find(|(root, _)| is_below(key, root)) {
            facts.on_device = Some(root);
        }
        // Also the last used file itself, or an older one of the project would come before it.
        if let Some((folder, path, moment)) = &project
            && is_below(key, folder)
        {
            facts.in_project = Some((*moment, path));
        }
    }
}

/// Tells each folder how many of its own files were used lately.
fn count_files_inside<'a>(
    files: &HashMap<String, Facts<'a, Path>>,
    folders: &mut HashMap<String, Facts<'a, Path>>,
    blocked: &Blocked,
) {
    for (file_key, file) in files.iter().filter(|(_, file)| file.used_this_week()) {
        let (Some((key, _)), Some(folder)) = (file_key.rsplit_once('\\'), file.what.parent()) else { continue };
        if !blocked.has_item(key, ItemKind::Folder) {
            let facts = folders.entry(key.to_owned()).or_insert_with(|| Facts::new(folder));
            facts.add_file_inside(file.last_use);
            // The map's order changes on every run, so one spelling is chosen in a fixed way.
            facts.what = facts.what.as_os_str().min(folder.as_os_str()).as_ref();
        }
    }
}

/// What is known about each installed app that was ever used.
fn app_facts<'a>(
    apps: &'a [AppUse],
    uses: &[(String, &Use)],
    project: Option<&'a Path>,
    blocked: &Blocked,
    clock: &Clock,
) -> HashMap<String, Facts<'a, str>> {
    let mut all = HashMap::new();
    for app in apps {
        let key = app.id.to_lowercase();
        if !blocked.has_app(&key) {
            let facts = all.entry(key).or_insert_with(|| Facts::new(app.id.as_str()));
            if let Some(time) = app.last_used {
                facts.open(clock.moment(time));
            }
        }
    }
    let project = project.map(|folder| (path_key(folder), folder));
    for (app, one) in uses {
        let Some(facts) = all.get_mut(app) else { continue };
        let moment = clock.moment(one.time);
        facts.open(moment);
        if let Some((project, folder)) = &project
            && one.path.parent().is_some_and(|parent| path_key(parent) == *project)
        {
            facts.use_with_project(moment, folder);
        }
    }
    all
}

/// The best candidates that `keep` accepts, in their final order.
fn best<T: ToOwned + ?Sized>(
    all: HashMap<String, Facts<T>>,
    keep: &dyn Fn(&str, &T) -> bool,
    stopped: &dyn Fn() -> bool,
) -> Option<Vec<Suggestion<T::Owned>>> {
    let mut ranked: Vec<_> = all
        .iter()
        .filter_map(|(key, facts)| facts.score().map(|(points, _)| (points, facts.last_use, key, facts)))
        .collect();
    ranked.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.cmp(b.2)));

    let mut chosen = Vec::new();
    for (_, _, key, facts) in ranked {
        if chosen.len() == MOST_SUGGESTIONS {
            break;
        }
        // Looking at a disk can be slow, so this is checked before each look.
        if stopped() {
            return None;
        }
        if keep(key, facts.what)
            && let Some((_, reason)) = facts.score()
        {
            chosen.push(Suggestion { what: facts.what.to_owned(), reason });
        }
    }
    Some(chosen)
}
