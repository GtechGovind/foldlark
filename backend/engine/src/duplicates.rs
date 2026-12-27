//! Finds files with the same content: by size, then by a part, then by all of it.

use std::{
    cmp::Reverse,
    collections::HashSet,
    fs, io,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::duplicates::{Copies, FileCopy, same},
};
use backend_system::{
    folders::{identify, long_path},
    operations::{Fingerprint, fingerprint, is_quick_enough, quick_fingerprint},
};

use crate::{
    Cancel, Events, Running,
    operations::{is_cloud_only, is_gone, protected_places, real},
};

/// The page hears this often how far the search is.
const TELL_EVERY: Duration = Duration::from_millis(100);
/// Places of Windows in the root of a drive.
const NOT_FOR_USERS: [&str; 2] = ["$Recycle.Bin", "System Volume Information"];

/// Finds files with the same content.
#[derive(Clone, Copy)]
pub struct Duplicates;

/// What a search tells the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    /// Files seen so far.
    Looking(u64),
    /// Files of one size are being read. Bytes read, and bytes that have to be at most.
    Comparing { done: u64, total: u64 },
    /// Always the last one, unless the search was cancelled. What wastes most comes first.
    Found { copies: Vec<Copies>, left_out: LeftOut },
}

/// Files and folders that were not compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Files that are only in the cloud. Comparing would download them.
    pub cloud: u64,
    /// Folders and files that could not be read.
    pub unreadable: u64,
}

struct Seen {
    path: ItemPath,
    size: u64,
    modified: Option<SystemTime>,
}

impl Duplicates {
    /// Looks in `folder` and everything below it. Dropping the answer stops the search.
    pub fn find(self, folder: ItemPath) -> io::Result<Running<Finding>> {
        Running::start("duplicates", move |events, cancel| {
            let job = Job::start(events::DUPLICATES_FIND);
            let mut search = Search { events, cancel, told: Instant::now(), left_out: LeftOut::default() };
            if let Some(copies) = search.run(&folder) {
                job.done(Some(copies.len() as u64));
                events.send(Finding::Found { copies, left_out: search.left_out });
            }
        })
    }

    /// The same copies without files that are gone by now, such as after a delete.
    pub fn still_there(self, copies: Vec<Copies>) -> io::Result<Running<Vec<Copies>>> {
        Running::start("duplicates left", move |events, _| {
            events.send(copies.into_iter().filter_map(|copies| copies.without(|path| is_gone(path))).collect());
        })
    }
}

struct Search<'a> {
    events: &'a Events<Finding>,
    cancel: &'a Cancel,
    told: Instant,
    left_out: LeftOut,
}

impl Search<'_> {
    /// `None` when it was cancelled.
    fn run(&mut self, folder: &Path) -> Option<Vec<Copies>> {
        let files = self.files_below(folder)?;
        let groups = self.without_links(same(files, |file| Some(file.size)))?;
        let total = groups.iter().flatten().map(|file| file.size).sum();
        let mut done = 0;
        let mut copies = Vec::new();
        for group in groups {
            let size = group[0].size;
            let count = group.len() as u64;
            for alike in self.same_by(group, |_, path| quick_fingerprint(path).ok())? {
                let whole = if is_quick_enough(size) {
                    vec![alike]
                } else {
                    let mut read = done;
                    self.same_by(alike, |search, path| search.whole(path, &mut read, total))?
                };
                copies.extend(whole.into_iter().filter_map(|group| {
                    let file = |file: Seen| FileCopy { path: file.path, modified: file.modified };
                    Copies::new(size, group.into_iter().map(file).collect())
                }));
            }
            // Those that a quick look told apart are done as well.
            done += size * count;
            self.tell(Finding::Comparing { done, total });
        }
        copies.sort_by_cached_key(|copies| {
            let first = copies.files().next().map(|(file, _)| file.path.clone());
            (Reverse(copies.wasted()), first)
        });
        (!self.cancel.is_stopped()).then_some(copies)
    }

    /// Every file that has something in it and is on this PC. Links to other folders are not followed.
    fn files_below(&mut self, folder: &Path) -> Option<Vec<Seen>> {
        // Programs often need their copies. Whoever looks inside such a folder wants to know, though.
        let places = protected_places();
        let closed: HashSet<&ItemPath> = places.system.iter().chain(&places.programs).collect();
        let (mut files, mut folders) = (Vec::new(), vec![folder.to_owned()]);
        while let Some(folder) = folders.pop() {
            if self.cancel.is_stopped() {
                return None;
            }
            let Some(entries) = long_path(&folder).ok().and_then(|exact| fs::read_dir(exact).ok()) else {
                self.left_out.unreadable += 1;
                continue;
            };
            for entry in entries.flatten() {
                let path = folder.join(entry.file_name());
                match entry.metadata() {
                    Ok(data) if data.is_symlink() => {}
                    Ok(data) if data.is_dir() => {
                        let is_closed = closed.contains(&real(&path))
                            || NOT_FOR_USERS.iter().any(|name| entry.file_name().eq_ignore_ascii_case(name));
                        if !is_closed {
                            folders.push(path);
                        }
                    }
                    Ok(data) if data.len() == 0 => {}
                    Ok(data) if is_cloud_only(&data) => self.left_out.cloud += 1,
                    Ok(data) => files.push(Seen { path, size: data.len(), modified: data.modified().ok() }),
                    Err(_) => self.left_out.unreadable += 1,
                }
            }
            self.tell(Finding::Looking(files.len() as u64));
        }
        Some(files)
    }

    /// Leaves out files with more than one name. Deleting one of the names would free nothing.
    fn without_links(&mut self, groups: Vec<Vec<Seen>>) -> Option<Vec<Vec<Seen>>> {
        let mut left = Vec::new();
        for mut group in groups {
            if self.cancel.is_stopped() {
                return None;
            }
            // What cannot be asked cannot be read either, and is counted there.
            group.retain(|file| identify(&file.path).map_or(true, |known| known.names < 2));
            if group.len() > 1 {
                left.push(group);
            }
        }
        Some(left)
    }

    /// Divides files by a fingerprint. Those that cannot be read are left out.
    fn same_by(
        &mut self,
        group: Vec<Seen>,
        mut print: impl FnMut(&mut Self, &Path) -> Option<Fingerprint>,
    ) -> Option<Vec<Vec<Seen>>> {
        let mut known = Vec::with_capacity(group.len());
        for file in group {
            let print = print(self, &file.path);
            if self.cancel.is_stopped() {
                return None;
            }
            match print {
                Some(print) => known.push((print, file)),
                None => self.left_out.unreadable += 1,
            }
        }
        let groups = same(known, |(print, _)| Some(*print));
        Some(groups.into_iter().map(|group| group.into_iter().map(|(_, file)| file).collect()).collect())
    }

    fn whole(&mut self, path: &Path, done: &mut u64, total: u64) -> Option<Fingerprint> {
        let cancel = self.cancel;
        let mut read = |bytes| {
            *done += bytes;
            // A file that grows meanwhile must not lead beyond the end.
            self.tell(Finding::Comparing { done: (*done).min(total), total });
        };
        fingerprint(path, &|| cancel.is_stopped(), &mut read).ok()
    }

    fn tell(&mut self, finding: Finding) {
        if self.told.elapsed() >= TELL_EVERY {
            self.told = Instant::now();
            self.events.send(finding);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/duplicates.rs"]
mod tests;
