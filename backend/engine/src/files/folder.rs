//! The thread of one open folder: it lists, listens and answers.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::{Filter, Item, ItemKind, SortBy},
    navigation::{Place, is_remote},
    settings::View,
};
use backend_system::{
    apps::start_of_today,
    folders::{Change, Update},
};

use super::{
    DAY, FolderEvent, Gather, Look, Message, REPLACED_IN, Rows, SHOW_EVERY, SHOW_SHARE, below::Reading,
    changes::in_top, read::read,
};
use crate::{Cancel, Events, archives::Archives, far::Far, views::Views};

/// One open folder, on its own thread.
pub(super) struct Folder<'a> {
    pub(super) place: Place,
    /// Finds the items of a list.
    pub(super) gather: Option<Gather>,
    pub(super) archives: Archives,
    pub(super) look: Look,
    /// What was sent last, without `places`.
    pub(super) rows: Rows,
    pub(super) sorted: Vec<usize>,
    /// The group of each item. Empty when the folder is not divided.
    pub(super) ranks: Vec<i64>,
    /// The last text that could be used.
    pub(super) filter: Filter,
    /// Changes that came while the folder was being read.
    pub(super) waiting: VecDeque<Message>,
    /// Milliseconds the last change took.
    pub(super) cost: Arc<AtomicU64>,
    /// Only for a folder on another PC.
    pub(super) far: Option<Far>,
    /// Ends when the drive is let go, and the page stays open.
    pub(super) watching: Cancel,
    pub(super) messages: Receiver<Message>,
    pub(super) ask: Sender<Message>,
    pub(super) events: &'a Events<FolderEvent>,
    pub(super) cancel: &'a Cancel,
    pub(super) views: Option<Views>,
    pub(super) is_view_found: bool,
    /// The folder itself has been read. Folders inside it come after that.
    pub(super) is_listed: bool,
    /// The position of each folder in `rows.below.folders`.
    pub(super) numbers: HashMap<PathBuf, u32>,
    pub(super) reading: Reading,
    /// Where the items of the last rows are now, when some were taken out since.
    pub(super) moved: Option<Vec<Option<usize>>>,
}

impl Folder<'_> {
    /// `add_up` is called once the folder is listed. Its answers come as messages.
    pub(super) fn run(mut self, is_watched: bool, add_up: &dyn Fn(&Path)) -> Result<(), &'static str> {
        self.first_list()?;
        // The index knows neither servers nor what is in archives.
        if let Place::Folder(folder) = &self.place
            && self.rows.archive.is_none()
            && !is_remote(folder)
        {
            add_up(folder);
        }
        if !is_watched {
            self.events.send(FolderEvent::NotWatched);
        }
        loop {
            let message = match self.waiting.pop_front() {
                Some(message) => message,
                // Between two folders, whatever the user does comes first.
                None if self.reading.has_more() => match self.messages.try_recv() {
                    Ok(message) => message,
                    Err(_) if self.cancel.is_stopped() => break,
                    Err(_) => {
                        self.read_next();
                        continue;
                    }
                },
                None => match self.next_message() {
                    Some(message) => message,
                    None => break,
                },
            };
            match message {
                Message::StopReading => self.stop_reading(),
                Message::BelowAgain => self.read_below_again(),
                Message::BelowEnded => _ = self.events.send(FolderEvent::NotWatched),
                Message::Look(look) => {
                    self.set_look(look);
                    // Someone who types faster than we filter only needs the last result.
                    self.take_looks();
                    self.send(None);
                }
                Message::FindView => {
                    self.is_view_found = false;
                    self.find_view();
                    self.sort();
                    self.send(None);
                }
                Message::NewDay => {
                    self.sort();
                    self.send(None);
                }
                Message::ListAgain => self.list_again()?,
                // These are about the folder that the archive is in. Its list is kept, so asking again is quick.
                Message::Update(_) if self.rows.archive.is_some() => self.list_again()?,
                Message::Update(update) => {
                    let started = Instant::now();
                    match update {
                        Update::Below(changes) => self.change_below(changes),
                        Update::Changes(changes) => self.change(in_top(changes)),
                        Update::ListAgain => self.list_again()?,
                    }
                    self.cost.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
                }
                Message::Sizes(sizes) => self.set_sizes(sizes),
                Message::WatchEnded("not_found") => return Err("not_found"),
                // Following it ended, but the folder may still be there. Listing says the real reason when not.
                Message::WatchEnded(_) => {
                    self.list_again()?;
                    self.events.send(FolderEvent::NotWatched);
                }
                Message::Stop => break,
            }
            if self.cancel.is_stopped() {
                break;
            }
        }
        Ok(())
    }

    /// Waits for the next message. Groups of dates are also made again when a new day starts.
    pub(super) fn next_message(&self) -> Option<Message> {
        // Only the groups of dates change by themselves.
        if self.look.group != Some(SortBy::Date) {
            return self.messages.recv().ok();
        }
        let since_midnight = SystemTime::now().duration_since(start_of_today()).unwrap_or_default();
        let wait = Duration::from_secs(DAY + 1).saturating_sub(since_midnight);
        match self.messages.recv_timeout(wait) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => Some(Message::NewDay),
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    /// A folder on another PC starts with what it held the last time, until that PC answers.
    pub(super) fn show_last_known(&mut self) {
        let (Some(far), Place::Folder(folder)) = (&self.far, &self.place) else { return };
        // Also without a list: rows that are sent while the other PC is silent are not all there is.
        self.rows.is_loading = true;
        if let Some(items) = far.last_list(folder) {
            self.rows.items = items;
            self.rows.is_last_known = true;
            self.find_view();
            self.sort();
            self.send(None);
        }
    }

    pub(super) fn look_meanwhile(&mut self) {
        if self.take_looks() {
            self.send(None);
        }
    }

    /// Keeps the list for the next time. One that was cut short would hide what is there.
    pub(super) fn remember(&self) {
        if self.cancel.is_stopped() || self.rows.is_last_known || self.rows.archive.is_some() {
            return;
        }
        if let (Some(far), Place::Folder(folder)) = (&self.far, &self.place) {
            far.remember(folder, &self.rows.items);
        }
    }

    pub(super) fn first_list(&mut self) -> Result<(), &'static str> {
        if self.rows.is_last_known {
            self.list_again()?;
            self.is_listed = true;
            if self.show_below(&self.look.open.clone(), self.look.is_flat) {
                self.sort();
                self.send(None);
            }
            return Ok(());
        }
        self.rows.is_loading = true;
        let mut shown_at = None;
        // What went into the list since it was last shown.
        let mut cost = Duration::ZERO;
        let (place, gather, cancel) = (self.place.clone(), self.gather.take(), self.cancel);
        let archives = self.archives.clone();
        let listed = read(&place, gather.as_ref(), &archives, cancel, &mut |items, bin| {
            let started = Instant::now();
            // Empty ones only say that another PC is still silent.
            let has_items = !items.is_empty();
            Arc::make_mut(&mut self.rows.items).extend(items);
            Arc::make_mut(&mut self.rows.bin).extend(bin);
            if has_items {
                self.find_view();
            }
            let is_new = has_items | self.take_looks();
            // A long list that comes slowly must not be sorted for most of the time.
            let is_due = shown_at.is_none_or(|at: Instant| at.elapsed() >= SHOW_EVERY.max(cost * SHOW_SHARE));
            if is_new && is_due {
                cost = Duration::ZERO;
                self.sort();
                self.send(None);
                shown_at = Some(Instant::now());
            }
            cost += started.elapsed();
        });
        self.gather = gather;
        self.rows.archive = listed?;
        self.rows.is_loading = false;
        // An empty folder sends no items, but may have a view of its own.
        self.find_view();
        self.is_listed = true;
        self.show_below(&self.look.open.clone(), self.look.is_flat);
        self.sort();
        self.send(None);
        self.remember();
        Ok(())
    }

    /// Takes over the view of this folder, once, when its first items say what is inside.
    pub(super) fn find_view(&mut self) {
        if self.is_view_found {
            return;
        }
        self.is_view_found = true;
        let Some(views) = &self.views else { return };
        let found = views.find(&self.place, &self.rows.items);
        let View { group_by, folded, .. } = &found.view;
        self.look.order = found.view.order();
        (self.look.group, self.look.folded) = (*group_by, folded.clone());
        self.events.send(FolderEvent::View(found));
    }

    pub(super) fn list_again(&mut self) -> Result<(), &'static str> {
        self.wait_for_archive();
        let (mut items, mut bin) = (Vec::new(), Vec::new());
        let (place, gather, cancel) = (self.place.clone(), self.gather.take(), self.cancel);
        let archives = self.archives.clone();
        let listed = read(&place, gather.as_ref(), &archives, cancel, &mut |more, more_bin| {
            items.extend(more);
            bin.extend(more_bin);
            self.look_meanwhile();
        });
        self.gather = gather;
        self.rows.archive = listed?;
        if self.cancel.is_stopped() {
            return Ok(());
        }
        (self.rows.is_loading, self.rows.is_last_known) = (false, false);
        if self.place.is_gathered() {
            self.replace_gathered(items, bin);
            return Ok(());
        }
        if self.rows.archive.is_some() && items == *self.rows.items {
            return Ok(());
        }
        let names: HashSet<&str> = items.iter().map(|item| item.name.as_str()).collect();
        let top = |item: &usize| self.rows.below.folder(*item) == Path::new("");
        let own = (0..self.rows.items.len()).filter(top).map(|item| &self.rows.items[item]);
        let gone = own.filter(|item| !names.contains(item.name.as_str()));
        let mut changes: Vec<Change> = gone.map(|item| Change::Removed(item.name.clone())).collect();
        // Names repeat in the folders inside, so only this one's own items count.
        let own = (0..self.rows.items.len()).filter(top).map(|item| &self.rows.items[item]);
        let kinds: HashMap<&str, ItemKind> = own.map(|item| (item.name.as_str(), item.kind)).collect();
        // A folder where a file was cannot be the same thing.
        let is_same = |item: &Item| kinds.get(item.name.as_str()).is_none_or(|kind| *kind == item.kind);
        changes.extend(
            items.into_iter().map(|item| if is_same(&item) { Change::Changed(item) } else { Change::Replaced(item) }),
        );
        self.change(in_top(changes));
        self.read_below_again();
        Ok(())
    }

    /// A changed archive takes the place of the old one, and in between there is none. That is not the end of it.
    pub(super) fn wait_for_archive(&self) {
        let (Place::Folder(folder), true) = (&self.place, self.rows.archive.is_some()) else { return };
        let started = Instant::now();
        let is_away = || self.archives.split(folder).is_none();
        while is_away() && started.elapsed() < REPLACED_IN && !self.cancel.is_stopped() {
            thread::sleep(Duration::from_millis(20));
        }
    }
}
