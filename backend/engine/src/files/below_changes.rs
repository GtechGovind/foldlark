//! Follows what happens in the folders inside the open one.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc},
    thread,
    time::Duration,
};

use backend_core::navigation::is_remote;
use backend_system::folders::{Change, FolderWatch, Update};

use super::{FAR_LIMIT, Folder, FolderEvent, Message, SHARE};

impl Folder<'_> {
    /// Changes in folders inside the open one. Those that are not shown do not matter.
    pub(super) fn change_below(&mut self, changes: Vec<(PathBuf, Change)>) {
        let shown = changes.into_iter().filter_map(|(folder, change)| Some((*self.numbers.get(&folder)?, change)));
        let shown: Vec<_> = shown.filter(|(folder, _)| *folder != 0).collect();
        if !shown.is_empty() {
            self.change(shown);
        }
    }

    /// Folders that are gone or have another name now take everything in them along. New ones are read.
    pub(super) fn folders_changed(&mut self, gone: &HashSet<PathBuf>, new: &[(u32, String)]) {
        if self.rows.below.folders.is_empty() {
            return;
        }
        if !gone.is_empty() {
            self.forget(|folder| folder.ancestors().any(|above| gone.contains(above)));
        }
        if self.rows.below.is_flat && !self.rows.below.is_cut {
            for (folder, name) in new {
                let folder = self.rows.below.folders[*folder as usize].join(name);
                if !self.numbers.contains_key(&folder) {
                    let at = self.number(&folder);
                    self.reading.to_read.push_back(at);
                }
            }
        }
    }

    /// After too many changes at once, or because the user asked.
    pub(super) fn read_below_again(&mut self) {
        let (open, is_flat) = (self.rows.below.open.clone(), self.rows.below.is_flat);
        if !is_flat && open.is_empty() {
            return;
        }
        self.forget_below();
        (self.rows.below.is_flat, self.rows.below.open) = (false, Arc::default());
        self.show_below(&open, is_flat);
        self.sort();
        self.send(None);
    }

    pub(super) fn watch_below(&self, folder: &Path) {
        // An archive is followed as one file, and a server tells nobody about changes.
        if self.rows.archive.is_some() || is_remote(folder) {
            return;
        }
        let (ready, wait) = mpsc::channel();
        let (updates, cost, stop) = (self.ask.clone(), self.cost.clone(), self.watching.signal());
        let ended = self.ask.clone();
        // Windows cannot disconnect a network drive while this has it open.
        let far = self.far.as_ref();
        let alive = far.map(|far| far.watches(folder, &self.watching, move || _ = ended.send(Message::BelowEnded)));
        let folder = folder.to_owned();
        let watch = move || {
            let watch =
                stop.map_err(|_| ()).and_then(|stop| Ok((stop, FolderWatch::open_below(&folder).map_err(drop)?)));
            // Failed sends mean the folder was closed.
            let _ = ready.send(watch.is_ok());
            let Ok((stop, watch)) = watch else { return };
            let rest = || Duration::from_millis(cost.load(Ordering::Relaxed)) * SHARE;
            let mut send = |update| {
                let message = match update {
                    Update::ListAgain => Message::BelowAgain,
                    update => Message::Update(update),
                };
                let _ = updates.send(message);
            };
            let ended = watch.run(&stop, &rest, &mut send);
            drop(alive);
            if ended.is_err() {
                let _ = updates.send(Message::BelowEnded);
            }
        };
        let thread = thread::Builder::new().name("folders below".into()).spawn(watch);
        // Another PC may be silent, and the folder still has to answer.
        if thread.is_err() || !wait.recv_timeout(FAR_LIMIT).unwrap_or(false) {
            self.events.send(FolderEvent::NotWatched);
        }
    }
}
