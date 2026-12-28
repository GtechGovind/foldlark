//! How files look to other installed programs. Their code runs in `plugins/shell-host`, which may crash on any file.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

use backend_core::logs::{Job, events::SHELL_ICONS};
use backend_system::media::{self, Pixels, save_thumbnail, saved_thumbnail};
use plugin_api::{
    Plugin, PluginError,
    shell::{Ask, Badge as SentBadge, Image, LookAt, LookPart},
};

use super::{Parts, Picture, pictures::Slots};
use crate::{Cancel, Events, Shared};

/// The plugin skips a file after 2 seconds, so more silence means that it hangs itself.
const SILENCE: Duration = Duration::from_secs(5);
/// No file has more signs than this.
const MOST_BADGES: usize = 4;

/// A file, and what to ask other programs about it. Badges come always.
#[derive(Clone, Debug)]
pub struct LookWanted {
    /// Given back with the answer.
    pub id: usize,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// An icon of its own, such as a shortcut has.
    pub icon: bool,
    /// A picture of what is inside.
    pub inside: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    Icon(Picture),
    Inside(Picture),
    Badges(Vec<Badge>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Badge {
    Link,
    Shared,
    /// From another program: as large as the icon, see-through around the sign.
    Other(Picture),
}

pub struct Others {
    /// Not the one for menus, so that a crash here closes no menu.
    plugin: Plugin,
    /// One question at a time. Otherwise two would fail when one file makes the plugin crash.
    turn: Slots,
    /// Files that made it crash or hang. They are not asked about again.
    bad: Mutex<HashSet<(PathBuf, Option<SystemTime>)>>,
}

impl Others {
    pub fn new(shared: &Shared) -> Self {
        Self { plugin: Plugin::new("shell-host", &shared.data), turn: Slots::new(1), bad: Mutex::default() }
    }

    fn bad(&self) -> MutexGuard<'_, HashSet<(PathBuf, Option<SystemTime>)>> {
        self.bad.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn looks(parts: &Parts, mut wanted: Vec<LookWanted>, edge: u32, events: &Events<(usize, Look)>, cancel: &Cancel) {
    let others = &parts.others;
    let Some(_turn) = others.turn.take(cancel) else { return };
    let job = Job::start(SHELL_ICONS);
    let saved = parts.saved().ok();
    wanted.retain_mut(|file| {
        if let Some(pixels) = saved.filter(|_| file.inside).and_then(|saved| saved_thumbnail(&key(file), edge, saved)) {
            file.inside = false;
            if pixels == bad_mark() {
                return false;
            }
            events.send((file.id, Look::Inside(pixels.into())));
        }
        !others.bad().contains(&(file.path.clone(), file.modified))
    });

    let mut found = 0;
    let mut left = &wanted[..];
    while !left.is_empty() {
        let mut begun = None;
        let files = left.iter().map(|file| LookAt { path: file.path.clone(), icon: file.icon, inside: file.inside });
        let ask = Ask::Looks { files: files.collect(), edge };
        let mut on_part = |part| {
            let (at, look) = match part {
                LookPart::Begins(at) => return begun = Some(at),
                LookPart::Icon(at, icon) => (at, picture(icon, edge).map(Look::Icon)),
                LookPart::Inside(at, inside) => {
                    let inside = Some(inside).filter(|inside| inside.is_whole(edge));
                    if let (Some(file), Some(saved), Some(inside)) = (left.get(at), saved, &inside) {
                        save_thumbnail(&key(file), edge, saved, &pixels(inside.clone()));
                    }
                    (at, inside.map(|inside| Look::Inside(pixels(inside).into())))
                }
                LookPart::Badges(at, badges) => (at, Some(Look::Badges(known(badges, edge)))),
            };
            if let (Some(file), Some(look)) = (left.get(at), look) {
                found += 1;
                events.send((file.id, look));
            }
        };
        let answer: Result<(), _> = others.plugin.call(&ask, SILENCE, &|| cancel.is_stopped(), &mut on_part);
        match (answer, begun) {
            (Ok(()), _) => break,
            // The file that it worked on keeps its plain icon. The others get another try.
            (Err(PluginError::Broken | PluginError::TooSlow), Some(at)) if at < left.len() => {
                let file = &left[at];
                others.bad().insert((file.path.clone(), file.modified));
                if let Some(saved) = saved.filter(|_| file.inside) {
                    // So that it is still known after the app was closed.
                    save_thumbnail(&key(file), edge, saved, &bad_mark());
                }
                left = &left[at + 1..];
            }
            // Dropping the job logs that it was cancelled.
            (Err(PluginError::Stopped), _) => return,
            (Err(error), _) => return job.failed(error.code()),
        }
    }
    job.done(Some(found));
}

fn key(file: &LookWanted) -> media::Wanted {
    media::Wanted { path: file.path.clone(), size: file.size, modified: file.modified }
}

/// Saved in place of a picture for a file that made the plugin crash.
fn bad_mark() -> Pixels {
    Pixels { width: 1, height: 1, rgba: vec![0; 4] }
}

fn known(badges: Vec<SentBadge>, edge: u32) -> Vec<Badge> {
    let known = |badge| match badge {
        SentBadge::Link => Some(Badge::Link),
        SentBadge::Shared => Some(Badge::Shared),
        SentBadge::Other(image) => picture(image, edge).map(Badge::Other),
    };
    badges.into_iter().take(MOST_BADGES).filter_map(known).collect()
}

/// `None` when its size is not what it says, or larger than asked for.
fn picture(image: Image, edge: u32) -> Option<Picture> {
    image.is_whole(edge).then(|| image.into())
}

fn pixels(image: Image) -> Pixels {
    Pixels { width: image.width, height: image.height, rgba: image.rgba }
}
