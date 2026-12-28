//! What many items would be called, shown while the user still changes the steps. Nothing is renamed here.

use std::{
    collections::HashMap,
    io,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::is_remote,
    operations::{
        rename_many::NewName,
        rename_rules::{Photo, RenameRules, Renamer, Subject},
    },
};
use backend_system::{apps::clock_offset_at, media::photo_facts};

use super::rename_many::check;
use crate::{Cancel, Events, Running, archives::Archives, media::is_picture};

/// Pictures are read by this many threads. More only make a slow disk slower.
const READERS: usize = 4;
const TELL_EVERY: Duration = Duration::from_millis(100);

/// One of the items to rename.
#[derive(Clone, Debug)]
pub struct ToRename {
    pub path: ItemPath,
    pub kind: ItemKind,
    pub changed: Option<SystemTime>,
}

/// The items of one batch rename. Remembers what is written in the pictures, so that it is read once.
#[derive(Clone)]
pub struct RenameList {
    archives: Archives,
    items: Arc<Vec<ToRename>>,
    photos: Arc<Mutex<HashMap<usize, Option<Photo>>>>,
}

#[derive(Clone, Debug)]
pub enum NewNamesEvent {
    /// So many pictures are read, of so many.
    Reading(usize, usize),
    /// The last event.
    Names(NewNames),
}

/// One line for each item, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewNames {
    pub lines: Vec<NewLine>,
    /// How many items get another name.
    pub changed: usize,
    /// How many of them cannot have it.
    pub problems: usize,
    /// The step whose regex is not finished. Then nothing else is known.
    pub bad_regex: Option<usize>,
    /// So many names were written, and there are more or fewer items. Then nothing else is known.
    pub other_count: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewLine {
    /// `None` when the item has no such date or photo detail. It is left alone then.
    pub name: Option<String>,
    /// Why the item cannot get this name.
    pub problem: Option<&'static str>,
}

impl RenameList {
    pub(super) fn new(archives: &Archives, items: Vec<ToRename>) -> Self {
        Self { archives: archives.clone(), items: Arc::new(items), photos: Arc::default() }
    }

    pub fn items(&self) -> &[ToRename] {
        &self.items
    }

    /// The new names after `rules`, checked against the disk as it is now. Drop it to stop.
    pub fn preview(&self, rules: RenameRules) -> io::Result<Running<NewNamesEvent>> {
        let this = self.clone();
        Running::start("new names", move |events, cancel| {
            if let Some(names) = this.names(&rules, events, cancel) {
                events.send(NewNamesEvent::Names(names));
            }
        })
    }

    /// The names as the user wrote them, one in each line and in the order of the items.
    pub fn preview_text(&self, text: String) -> io::Result<Running<NewNamesEvent>> {
        let this = self.clone();
        Running::start("new names", move |events, _| {
            let mut lines: Vec<&str> = text.lines().collect();
            // `lines` hears nothing of an empty last line, and no text at all is one empty name.
            if text.is_empty() || (text.ends_with('\n') && lines.len() < this.items.len()) {
                lines.push("");
            }
            let names = match lines.len() {
                count if count == this.items.len() => {
                    this.checked(lines.into_iter().map(|line| Some(line.to_owned())).collect())
                }
                count => NewNames { other_count: Some(count), ..NewNames::default() },
            };
            events.send(NewNamesEvent::Names(names));
        })
    }

    /// Only the items that get another name, for `Task::RenameMany`.
    pub fn changes(&self, names: &NewNames) -> Vec<NewName> {
        let lines = self.items.iter().zip(&names.lines);
        lines.filter_map(|(item, line)| Some((item.path.clone(), new_name(item, line.name.as_ref()?)?))).collect()
    }

    fn names(&self, rules: &RenameRules, events: &Events<NewNamesEvent>, cancel: &Cancel) -> Option<NewNames> {
        let renamer = match Renamer::new(rules, &clock_offset_at) {
            Ok(renamer) => renamer,
            Err(bad) => return Some(NewNames { bad_regex: Some(bad.0), ..NewNames::default() }),
        };
        if rules.needs_photos() {
            self.read_photos(events, cancel);
        }
        let photos = self.photos();
        let mut names = Vec::with_capacity(self.items.len());
        for (at, item) in self.items.iter().enumerate() {
            if cancel.is_stopped() {
                return None;
            }
            let old = item.path.file_name().unwrap_or_default().to_string_lossy();
            let photo = photos.get(&at).and_then(Option::as_ref);
            names.push(renamer.name(&Subject { name: &old, kind: item.kind, changed: item.changed, photo }, at));
        }
        drop(photos);
        Some(self.checked(names))
    }

    /// One name for each item, compared with what is on the disk.
    fn checked(&self, new: Vec<Option<String>>) -> NewNames {
        let mut names = NewNames { lines: Vec::with_capacity(new.len()), ..NewNames::default() };
        let (mut wanted, mut places) = (Vec::new(), Vec::new());
        for (at, (item, name)) in self.items.iter().zip(new).enumerate() {
            if let Some(new) = name.as_ref().and_then(|name| new_name(item, name)) {
                wanted.push((item.path.clone(), new));
                places.push(at);
            }
            names.lines.push(NewLine { name, problem: None });
        }
        for (at, problem) in places.into_iter().zip(check(&self.archives, &wanted).0) {
            names.lines[at].problem = problem;
            names.problems += usize::from(problem.is_some());
        }
        names.changed = wanted.len();
        names
    }

    /// Reads the pictures that were not read before. Stopping it keeps what is there.
    fn read_photos(&self, events: &Events<NewNamesEvent>, cancel: &Cancel) {
        let known = self.photos();
        let is_new = |(at, item): &(usize, &ToRename)| {
            !known.contains_key(at)
                && item.kind == ItemKind::File
                && is_picture(&item.path)
                // Out there the date in a picture is only known once it is on this PC.
                && !is_remote(&item.path)
                && !self.archives.is_inside(&item.path)
        };
        let new: Vec<(usize, &ToRename)> = self.items.iter().enumerate().filter(is_new).collect();
        drop(known);
        let next = AtomicUsize::new(0);
        let read = |tell: &mut dyn FnMut(usize)| {
            while !cancel.is_stopped() {
                let done = next.fetch_add(1, Ordering::Relaxed);
                let Some((at, item)) = new.get(done) else { break };
                let photo = photo_facts(&item.path).ok().map(|(facts, camera)| Photo {
                    taken: facts.taken,
                    camera,
                    width: facts.width,
                    height: facts.height,
                });
                self.photos().insert(*at, photo);
                tell(done);
            }
        };
        thread::scope(|scope| {
            for _ in 1..READERS.min(new.len()) {
                // With fewer threads it only takes longer.
                let _ = thread::Builder::new().name("photo facts".into()).spawn_scoped(scope, || read(&mut |_| ()));
            }
            let mut told = Instant::now();
            read(&mut |done| {
                if told.elapsed() >= TELL_EVERY {
                    told = Instant::now();
                    events.send(NewNamesEvent::Reading(done, new.len()));
                }
            });
        });
    }

    fn photos(&self) -> std::sync::MutexGuard<'_, HashMap<usize, Option<Photo>>> {
        self.photos.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn new_name(item: &ToRename, name: &str) -> Option<String> {
    item.path.file_name().is_none_or(|old| old != name).then(|| name.to_owned())
}

#[cfg(test)]
#[path = "../../tests/unit/operations/new_names.rs"]
mod tests;
