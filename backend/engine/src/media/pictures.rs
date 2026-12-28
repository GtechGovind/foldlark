//! Many small pictures at once, on a few threads.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Condvar, Mutex, PoisonError},
    thread,
    time::Duration,
};

use backend_core::{
    logs::{Job, events::THUMBS_LOAD},
    navigation::is_remote,
};
use backend_system::{
    folders::own_icon,
    media::{self, IconOf, load_icon, load_thumbnails},
};

use super::{Parts, Picture, Wanted, is_picture};
use crate::{Cancel, Events};

/// How often a waiting worker looks whether it is still needed.
const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// Lets only a few workers run at once, over all jobs.
pub struct Slots {
    free: Mutex<usize>,
    freed: Condvar,
}

/// Permission to work, given back when dropped.
pub struct Slot<'a>(&'a Slots);

impl Slots {
    pub fn new(count: usize) -> Self {
        Self { free: Mutex::new(count), freed: Condvar::new() }
    }

    /// Waits for a turn. `None` when the job was cancelled first.
    pub fn take(&self, cancel: &Cancel) -> Option<Slot<'_>> {
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        while !cancel.is_stopped() {
            if *free > 0 {
                *free -= 1;
                return Some(Slot(self));
            }
            free = self.freed.wait_timeout(free, LOOK_AGAIN).unwrap_or_else(PoisonError::into_inner).0;
        }
        None
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}

pub fn thumbnails(parts: &Parts, wanted: Vec<Wanted>, edge: u32, events: &Events<(usize, Picture)>, cancel: &Cancel) {
    let wanted: Vec<_> = wanted.into_iter().filter(|file| is_picture(&file.path) && !is_remote(&file.path)).collect();
    if wanted.is_empty() {
        return;
    }
    let Ok(saved) = parts.saved() else {
        return Job::start(THUMBS_LOAD).failed("no_saved_folder");
    };
    // Dealt out like cards, so that every worker starts with the files that matter most.
    let count = super::PICTURE_WORKERS.min(wanted.len());
    let mut lanes = vec![(Vec::new(), Vec::new()); count];
    for (index, file) in wanted.into_iter().enumerate() {
        let (ids, files) = &mut lanes[index % count];
        ids.push(file.id);
        files.push(media::Wanted { path: file.path, size: file.size, modified: file.modified });
    }
    let work = |(ids, files): &(Vec<usize>, Vec<media::Wanted>)| {
        let Some(_slot) = parts.picture_slots.take(cancel) else { return };
        load_thumbnails(files, edge, saved, &|| cancel.is_stopped(), &mut |batch| {
            for thumbnail in batch {
                // A file without a picture keeps its icon. The window left when sending fails.
                if let Ok(pixels) = thumbnail.result {
                    events.send((ids[thumbnail.index], pixels.into()));
                }
            }
        });
    };
    thread::scope(|scope| {
        for lane in &lanes[1..] {
            let started = thread::Builder::new().name("thumbnails".into()).spawn_scoped(scope, move || work(lane));
            if started.is_err() {
                // Windows has no thread to spare, so this one does the work.
                work(lane);
            }
        }
        work(&lanes[0]);
    });
}

pub fn icons(
    slots: &Slots,
    wanted: &[(usize, PathBuf)],
    edge: u32,
    events: &Events<(usize, Picture)>,
    cancel: &Cancel,
) {
    let Some(_slot) = slots.take(cancel) else { return };
    // Most files of a folder share a few kinds. The name is the ending, and a folder has none.
    let mut kinds: HashMap<Option<String>, Option<Picture>> = HashMap::new();
    for (id, path) in wanted {
        if cancel.is_stopped() {
            return;
        }
        let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let icon = if fs::metadata(path).is_ok_and(|details| details.is_dir()) {
            kinds.entry(None).or_insert_with(|| load(IconOf::Folder, edge)).clone()
        } else if ending == "exe" || ending == "ico" {
            // An online-only program is not read, so it gets the icon of its kind.
            load(IconOf::Program(path), edge).or_else(|| of_kind(&mut kinds, ending, edge))
        } else {
            of_kind(&mut kinds, ending, edge)
        };
        if let Some(icon) = icon
            && !events.send((*id, icon))
        {
            return;
        }
    }
}

pub fn folder_icons(
    slots: &Slots,
    wanted: &[(usize, PathBuf)],
    edge: u32,
    events: &Events<(usize, Picture)>,
    cancel: &Cancel,
) {
    let Some(_slot) = slots.take(cancel) else { return };
    for (id, folder) in wanted {
        if cancel.is_stopped() {
            return;
        }
        if let Some((file, number)) = own_icon(folder)
            && let Some(icon) = load(IconOf::Numbered(&file, number), edge)
            && !events.send((*id, icon))
        {
            return;
        }
    }
}

fn of_kind(kinds: &mut HashMap<Option<String>, Option<Picture>>, ending: String, edge: u32) -> Option<Picture> {
    kinds.entry(Some(ending.clone())).or_insert_with(|| load(IconOf::Type(&ending), edge)).clone()
}

/// Without an icon the list shows its own drawing, so the reason does not matter.
fn load(of: IconOf, edge: u32) -> Option<Picture> {
    load_icon(of, edge).ok().map(Picture::from)
}

#[cfg(test)]
#[path = "../../tests/unit/media/pictures.rs"]
mod tests;
