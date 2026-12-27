//! Opens folders, keeps them current, and sorts and filters their items.
//!
//! One thread owns each open folder and sends finished rows. Items, order and filter always
//! come together in one event, so rows can never point into another list.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use backend_core::{
    items::{Filter, Item, ItemPath, Show, SortOrder, remove_items, sort_items},
    logs::{Job, events},
    navigation::{Place, nearest_folder},
};
use backend_system::{
    apps::start_of_today,
    folders::{Change, FolderWatch, Update, list_folder},
    operations::{OperationError, list_recycle_bin},
};

use crate::{Cancel, Events, Running};

/// While a slow folder loads, its rows are sent again this often.
const SHOW_EVERY: Duration = Duration::from_millis(200);

const DAY: u64 = 24 * 60 * 60;

/// Folders and their items.
#[derive(Clone, Copy)]
pub struct Files;

/// How the rows are ordered and which are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub order: SortOrder,
    pub show: Show,
    /// What the user typed in the filter bar.
    pub filter: String,
}

/// Rows that are ready to draw.
#[derive(Clone, Debug, Default)]
pub struct Rows {
    pub items: Arc<Vec<Item>>,
    /// In the Recycle Bin, where each item is and was. Empty in a folder.
    pub bin: Arc<Vec<InBin>>,
    /// Positions in `items`, from top to bottom.
    pub visible: Vec<usize>,
    pub filtered_out: usize,
    /// The filter text cannot be used yet. These rows follow the last good one.
    pub is_filter_bad: bool,
    pub is_loading: bool,
    /// Set when the folder itself changed: where each item of the rows before is now.
    pub places: Option<Vec<Option<usize>>>,
}

/// The two places of a deleted item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InBin {
    /// Its file inside the bin. This names it when restoring.
    pub path: ItemPath,
    pub original: ItemPath,
}

#[derive(Debug)]
pub enum FolderEvent {
    Rows(Rows),
    /// The folder is shown, but later changes will not appear by themselves.
    NotWatched,
    /// The folder cannot be read, or no longer. Always the last event.
    Failed {
        /// A short fixed reason.
        code: &'static str,
        /// When the folder is gone: the closest folder above it that is still there.
        above: Option<ItemPath>,
    },
}

/// Talks to the thread of one open folder. Dropping it ends that thread.
pub struct OpenFolder(Sender<Message>);

enum Message {
    Look(Look),
    ListAgain,
    Update(Update),
    WatchEnded(&'static str),
    Stop,
}

impl Files {
    /// Lists a folder or the Recycle Bin and keeps sending rows until one of the two is dropped.
    pub fn open(&self, place: &Place, look: Look) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
        let (ask, messages) = mpsc::channel();
        let (place, updates) = (place.clone(), ask.clone());
        let running = Running::start("folder", move |events, cancel| {
            let is_watched = match &place {
                Place::Folder(folder) => watch(folder, updates, cancel),
                _ => true,
            };
            let mut folder = Folder {
                place: place.clone(),
                look: Look::default(),
                rows: Rows::default(),
                sorted: Vec::new(),
                filter: Filter::default(),
                waiting: VecDeque::new(),
                messages,
                events,
                cancel,
            };
            folder.set_look(look);
            let failed = folder.run(is_watched).err();
            if let Some(code) = failed {
                events.send(FolderEvent::Failed { code, above: above(&place, code) });
            }
        })?;
        Ok((running, OpenFolder(ask)))
    }

    /// Seconds to add to world time for the user's clock.
    pub fn clock_offset(&self) -> i64 {
        let midnight = start_of_today().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let behind = (midnight % DAY) as i64;
        // Midnight alone cannot tell 11 hours behind from 13 ahead. Far more people live ahead.
        if behind < 11 * 60 * 60 { -behind } else { DAY as i64 - behind }
    }
}

impl OpenFolder {
    /// Orders and filters the rows in another way.
    pub fn look(&self, look: Look) {
        self.send(Message::Look(look));
    }

    /// Reads the folder again and keeps what is on screen until then.
    pub fn refresh(&self) {
        self.send(Message::ListAgain);
    }

    fn send(&self, message: Message) {
        // The thread is gone after a failure, and the window was told about that.
        let _ = self.0.send(message);
    }
}

impl Drop for OpenFolder {
    fn drop(&mut self) {
        self.send(Message::Stop);
    }
}

/// Follows `folder` on a thread of its own. Returns once no change can be missed, false if it cannot be followed.
fn watch(folder: &Path, updates: Sender<Message>, cancel: &Cancel) -> bool {
    let (ready, wait) = mpsc::channel();
    let (folder, cancel) = (folder.to_owned(), cancel.clone());
    let thread = thread::Builder::new().name("folder watch".into()).spawn(move || {
        let watch = FolderWatch::open(&folder);
        // Failed sends below mean the folder was closed.
        let _ = ready.send(watch.is_ok());
        let Ok(watch) = watch else { return };
        let ended = watch.run(&|| cancel.is_stopped(), &mut |update| _ = updates.send(Message::Update(update)));
        if let Err(error) = ended {
            let _ = updates.send(Message::WatchEnded(error.code()));
        }
    });
    thread.is_ok() && wait.recv().unwrap_or(false)
}

struct Folder<'a> {
    place: Place,
    look: Look,
    /// What was sent last, without `places`.
    rows: Rows,
    sorted: Vec<usize>,
    /// The last text that could be used.
    filter: Filter,
    /// Changes that came while the folder was being read.
    waiting: VecDeque<Message>,
    messages: Receiver<Message>,
    events: &'a Events<FolderEvent>,
    cancel: &'a Cancel,
}

impl Folder<'_> {
    fn run(mut self, is_watched: bool) -> Result<(), &'static str> {
        self.first_list()?;
        if !is_watched {
            self.events.send(FolderEvent::NotWatched);
        }
        while let Some(message) = self.waiting.pop_front().or_else(|| self.messages.recv().ok()) {
            match message {
                Message::Look(look) => {
                    self.set_look(look);
                    // Someone who types faster than we filter only needs the last result.
                    self.take_looks();
                    self.send(None);
                }
                Message::ListAgain | Message::Update(Update::ListAgain) => self.list_again()?,
                Message::Update(Update::Changes(changes)) => self.change(changes),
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

    fn first_list(&mut self) -> Result<(), &'static str> {
        self.rows.is_loading = true;
        let mut shown_at = None;
        let (place, cancel) = (self.place.clone(), self.cancel);
        read(&place, cancel, &mut |items, bin| {
            Arc::make_mut(&mut self.rows.items).extend(items);
            Arc::make_mut(&mut self.rows.bin).extend(bin);
            self.take_looks();
            if shown_at.is_none_or(|at: Instant| at.elapsed() >= SHOW_EVERY) {
                self.sort();
                self.send(None);
                shown_at = Some(Instant::now());
            }
        })?;
        self.rows.is_loading = false;
        self.sort();
        self.send(None);
        Ok(())
    }

    fn list_again(&mut self) -> Result<(), &'static str> {
        let (mut items, mut bin) = (Vec::new(), Vec::new());
        read(&self.place, self.cancel, &mut |more, more_bin| {
            items.extend(more);
            bin.extend(more_bin);
        })?;
        if self.cancel.is_stopped() {
            return Ok(());
        }
        if self.place == Place::RecycleBin {
            self.replace_bin(items, bin);
            return Ok(());
        }
        let names: HashSet<&str> = items.iter().map(|item| item.name.as_str()).collect();
        let gone = self.rows.items.iter().filter(|item| !names.contains(item.name.as_str()));
        let mut changes: Vec<Change> = gone.map(|item| Change::Removed(item.name.clone())).collect();
        changes.extend(items.into_iter().map(Change::Changed));
        self.change(changes);
        Ok(())
    }

    /// Names may repeat in the bin, so its items are told apart by where they are now.
    fn replace_bin(&mut self, items: Vec<Item>, bin: Vec<InBin>) {
        let now: HashSet<&Path> = bin.iter().map(|item| item.path.as_path()).collect();
        let mut old = Arc::unwrap_or_clone(std::mem::take(&mut self.rows.bin));
        let gone: Vec<usize> = (0..old.len()).filter(|&item| !now.contains(old[item].path.as_path())).collect();
        old.retain(|item| now.contains(item.path.as_path()));
        let known: HashSet<ItemPath> = old.iter().map(|item| item.path.clone()).collect();
        let list = Arc::make_mut(&mut self.rows.items);
        let places = remove_items(list, &gone);
        for (item, place) in items.into_iter().zip(bin) {
            if !known.contains(&place.path) {
                list.push(item);
                old.push(place);
            }
        }
        self.rows.bin = Arc::new(old);
        self.sort();
        self.send(Some(places));
    }

    fn change(&mut self, changes: Vec<Change>) {
        let mut asked = HashSet::new();
        for change in &changes {
            match change {
                Change::Added(item) | Change::Changed(item) => _ = asked.insert(item.name.as_str()),
                Change::Renamed { from, to } => asked.extend([from.as_str(), to.name.as_str()]),
                Change::Removed(name) => _ = asked.insert(name),
            }
        }
        let items = Arc::make_mut(&mut self.rows.items);
        let mut found: HashMap<String, usize> = HashMap::new();
        for (position, item) in items.iter().enumerate() {
            if asked.contains(item.name.as_str()) {
                found.insert(item.name.clone(), position);
            }
        }
        let mut gone = Vec::new();
        for change in changes {
            let (item, position) = match change {
                Change::Removed(name) => {
                    gone.extend(found.remove(&name));
                    continue;
                }
                Change::Added(item) | Change::Changed(item) => {
                    let position = found.get(&item.name).copied();
                    (item, position)
                }
                // The row stays the same row, so it stays selected.
                Change::Renamed { from, to } => {
                    let replaced = found.get(&to.name).copied();
                    let position = found.remove(&from);
                    if position.is_some() {
                        gone.extend(replaced);
                    }
                    (to, position.or(replaced))
                }
            };
            let position = position.unwrap_or(items.len());
            found.insert(item.name.clone(), position);
            if position == items.len() { items.push(item) } else { items[position] = item }
        }
        let places = remove_items(items, &gone);
        self.sort();
        self.send(Some(places));
    }

    /// Takes the newest look and keeps everything else for later.
    fn take_looks(&mut self) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Look(look) => self.set_look(look),
                other => self.waiting.push_back(other),
            }
        }
    }

    fn set_look(&mut self, look: Look) {
        match Filter::new(&look.filter) {
            Ok(filter) => (self.filter, self.rows.is_filter_bad) = (filter, false),
            Err(_) => self.rows.is_filter_bad = true,
        }
        let is_order_new = look.order != self.look.order;
        self.look = look;
        if is_order_new {
            self.sort();
        }
    }

    fn sort(&mut self) {
        let cancel = self.cancel;
        if let Some(sorted) = sort_items(&self.rows.items, self.look.order, &|| cancel.is_stopped()) {
            self.sorted = sorted;
        }
    }

    fn send(&mut self, places: Option<Vec<Option<usize>>>) {
        let cancel = self.cancel;
        // Stopped means nobody waits for the rows any more.
        if cancel.is_stopped() {
            return;
        }
        let filtered = self.filter.apply(&self.rows.items, &self.sorted, self.look.show, &|| cancel.is_stopped());
        let Some(filtered) = filtered else { return };
        let rows = Rows { visible: filtered.visible, filtered_out: filtered.filtered_out, places, ..self.rows.clone() };
        self.events.send(FolderEvent::Rows(rows));
    }
}

fn above(place: &Place, code: &str) -> Option<ItemPath> {
    match place {
        Place::Folder(folder) if code == "not_found" => nearest_folder(folder.parent()?, Path::is_dir),
        _ => None,
    }
}

/// Reads all of `place` and gives it to `on_batch` in parts.
fn read(place: &Place, cancel: &Cancel, on_batch: &mut dyn FnMut(Vec<Item>, Vec<InBin>)) -> Result<(), &'static str> {
    let stopped = || cancel.is_stopped();
    match place {
        Place::Home => Ok(()),
        Place::Folder(folder) => list_folder(folder, &stopped, &mut |items| on_batch(items, Vec::new()))
            .map(drop)
            .map_err(|error| error.code()),
        Place::RecycleBin => list_bin(&stopped, on_batch),
    }
}

fn list_bin(stopped: &dyn Fn() -> bool, on_batch: &mut dyn FnMut(Vec<Item>, Vec<InBin>)) -> Result<(), &'static str> {
    let job = Job::start(events::FOLDER_OPEN);
    let mut count = 0;
    let listed = list_recycle_bin(stopped, &mut |found| {
        if count == 0 {
            job.step(".first_rows", Some(found.len() as u64));
        }
        count += found.len() as u64;
        let split = found.into_iter().map(|found| {
            // In the bin, the date that matters is when it was deleted.
            let item = Item { modified: found.deleted, ..found.item };
            (item, InBin { path: found.in_bin, original: found.original })
        });
        let (items, bin) = split.unzip();
        on_batch(items, bin);
    });
    match listed {
        Ok(()) => job.done(Some(count)),
        Err(OperationError::Cancelled) => drop(job),
        Err(error) => {
            job.failed(error.code());
            return Err(error.code());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend_core::items::{ItemKind, SortBy};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU32, Ordering},
    };

    /// A folder of its own for each test, removed afterwards.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new(files: &[&str]) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!("engine-files-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let folder = Self(std::env::temp_dir().join(name));
            fs::create_dir(&folder.0).unwrap();
            files.iter().for_each(|name| folder.file(name));
            folder
        }

        fn file(&self, name: &str) {
            fs::write(self.0.join(name), "test").unwrap();
        }

        fn open(&self, look: Look) -> (Running<FolderEvent>, OpenFolder) {
            Files.open(&Place::Folder(self.0.clone()), look).unwrap()
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            // One test removes the folder itself.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Waits for rows that fit, and checks on the way that no rows point past their items.
    fn rows_when(running: &Running<FolderEvent>, fits: impl Fn(&Rows) -> bool) -> Rows {
        loop {
            match running.next_blocking() {
                Some(FolderEvent::Rows(rows)) => {
                    assert!(rows.visible.iter().all(|&row| row < rows.items.len()));
                    if fits(&rows) {
                        return rows;
                    }
                }
                other => panic!("no such rows came: {other:?}"),
            }
        }
    }

    fn names(rows: &Rows) -> Vec<&str> {
        rows.visible.iter().map(|&row| rows.items[row].name.as_str()).collect()
    }

    fn filter(text: &str) -> Look {
        Look { filter: text.into(), ..Look::default() }
    }

    #[test]
    fn rows_come_sorted_and_follow_the_asked_order() {
        let folder = TestFolder::new(&["b10.txt", "b2.txt", "a.zip"]);
        let (running, open) = folder.open(Look::default());
        assert_eq!(names(&rows_when(&running, |rows| !rows.is_loading)), ["a.zip", "b2.txt", "b10.txt"]);
        open.look(Look { order: SortOrder { by: SortBy::Type, descending: true }, ..Look::default() });
        let rows = rows_when(&running, |_| true);
        assert_eq!(names(&rows), ["a.zip", "b2.txt", "b10.txt"]);
        assert!(rows.places.is_none());
    }

    #[test]
    fn changes_elsewhere_appear_and_say_where_items_went() {
        let folder = TestFolder::new(&["keep.txt", "gone.txt", "old.txt"]);
        let (running, _open) = folder.open(Look::default());
        let before = rows_when(&running, |rows| !rows.is_loading);
        let place = |rows: &Rows, name: &str| rows.items.iter().position(|item| item.name == name);
        let (keep, old) = (place(&before, "keep.txt").unwrap(), place(&before, "old.txt").unwrap());

        fs::rename(folder.0.join("old.txt"), folder.0.join("new.txt")).unwrap();
        let after = rows_when(&running, |rows| names(rows).contains(&"new.txt"));
        assert_eq!(after.places.as_ref().unwrap()[old], place(&after, "new.txt"));

        fs::remove_file(folder.0.join("gone.txt")).unwrap();
        let after = rows_when(&running, |rows| rows.items.len() == 2);
        assert_eq!(after.places.as_ref().unwrap()[keep], place(&after, "keep.txt"));

        folder.file("added.txt");
        let after = rows_when(&running, |rows| rows.items.len() == 3);
        assert_eq!(names(&after), ["added.txt", "keep.txt", "new.txt"]);
    }

    #[test]
    fn a_half_typed_filter_keeps_the_last_good_rows() {
        let folder = TestFolder::new(&["cat.jpg", "dog.jpg", "cat.txt"]);
        let (running, open) = folder.open(filter("*.jpg"));
        let rows = rows_when(&running, |rows| !rows.is_loading);
        assert_eq!((names(&rows), rows.filtered_out), (vec!["cat.jpg", "dog.jpg"], 1));
        open.look(filter("/c("));
        let rows = rows_when(&running, |_| true);
        assert!(rows.is_filter_bad);
        assert_eq!(names(&rows), ["cat.jpg", "dog.jpg"]);
        open.look(filter("/c(at)/"));
        let rows = rows_when(&running, |rows| !rows.is_filter_bad);
        assert_eq!(names(&rows), ["cat.jpg", "cat.txt"]);
    }

    #[test]
    fn listing_again_never_shows_an_item_twice() {
        let folder = TestFolder::new(&["a.txt", "b.txt"]);
        let (running, open) = folder.open(Look::default());
        rows_when(&running, |rows| !rows.is_loading);
        open.refresh();
        let rows = rows_when(&running, |rows| rows.places.is_some());
        assert_eq!(names(&rows), ["a.txt", "b.txt"]);
        assert_eq!(rows.places.unwrap(), [Some(0), Some(1)]);
    }

    #[test]
    fn a_missing_and_a_deleted_folder_both_say_so() {
        let folder = TestFolder::new(&[]);
        let (running, _open) = folder.open(Look::default());
        assert!(rows_when(&running, |rows| !rows.is_loading).items.is_empty());
        fs::remove_dir(&folder.0).unwrap();
        let gone = |event| match event {
            Some(FolderEvent::Failed { code: "not_found", above }) => above.as_deref() == folder.0.parent(),
            _ => false,
        };
        assert!(gone(running.next_blocking()));
        let (running, _open) = folder.open(Look::default());
        assert!(gone(running.next_blocking()));
    }

    #[test]
    fn a_folder_that_can_no_longer_be_followed_stays_on_screen() {
        let folder = TestFolder::new(&["a.txt"]);
        let (running, open) = folder.open(Look::default());
        rows_when(&running, |rows| !rows.is_loading);
        folder.file("b.txt");
        open.send(Message::WatchEnded("network"));
        assert_eq!(names(&rows_when(&running, |rows| rows.items.len() == 2)), ["a.txt", "b.txt"]);
        while let Some(event) = running.next_blocking() {
            match event {
                FolderEvent::Rows(_) => {}
                FolderEvent::NotWatched => return,
                FolderEvent::Failed { code, .. } => panic!("{code}"),
            }
        }
        panic!("the folder closed");
    }

    #[test]
    fn the_day_starts_at_midnight_on_the_users_clock() {
        let midnight = start_of_today().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
        let offset = Files.clock_offset();
        assert_eq!((midnight + offset) % DAY as i64, 0);
        assert!((-11 * 3600..=13 * 3600).contains(&offset));
    }

    #[test]
    fn closing_the_folder_ends_its_thread() {
        let folder = TestFolder::new(&["a.txt"]);
        let (running, open) = folder.open(Look::default());
        rows_when(&running, |rows| !rows.is_loading);
        drop(open);
        let started = Instant::now();
        assert!(running.next_blocking().is_none());
        assert!(started.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn deleted_items_with_the_same_name_stay_apart() {
        let item = |size| Item {
            name: "same.txt".into(),
            kind: ItemKind::File,
            size,
            modified: None,
            hidden: false,
            system: false,
            cloud_only: false,
        };
        let place = |name: &str| InBin { path: name.into(), original: "C:/same.txt".into() };
        let running = Running::start("test", move |events, cancel| {
            let rows = Rows {
                items: Arc::new(vec![item(1), item(2)]),
                bin: Arc::new(vec![place("one"), place("two")]),
                ..Rows::default()
            };
            let mut folder = Folder {
                place: Place::RecycleBin,
                look: Look::default(),
                rows,
                sorted: Vec::new(),
                filter: Filter::default(),
                waiting: VecDeque::new(),
                messages: mpsc::channel().1,
                events,
                cancel,
            };
            folder.replace_bin(vec![item(3), item(2)], vec![place("three"), place("two")]);
        })
        .unwrap();
        let rows = rows_when(&running, |_| true);
        assert_eq!(rows.items.iter().map(|item| item.size).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(*rows.bin, [place("two"), place("three")]);
        assert_eq!(rows.places.unwrap(), [None, Some(0)]);
    }
}
