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
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use backend_core::{
    items::{
        Filter, Filtered, Group, Item, ItemKind, ItemPath, Show, SortBy, SortOrder, Today, group_items, groups,
        remove_items, sort_items,
    },
    logs::{Job, events},
    navigation::{Place, nearest_folder, server_name},
};
use backend_system::{
    apps::start_of_today,
    folders::{Change, FolderError, FolderWatch, Update, list_folder},
    network::is_far,
    operations::{OperationError, list_recycle_bin},
};

use crate::{
    Cancel, Events, Running,
    far::Far,
    search::Search,
    sizes::{FolderSizes, follow},
};

/// While a slow folder loads, its rows are sent again this often.
const SHOW_EVERY: Duration = Duration::from_millis(200);

/// Showing changes may take one part in this many of the time. With 100,000 items it is slow work.
const SHARE: u32 = 20;

const DAY: u64 = 24 * 60 * 60;

/// A folder on another PC that cannot be opened in this time does not answer.
const FAR_LIMIT: Duration = Duration::from_secs(20);
/// How often the user's wishes are heard while another PC is silent.
const CHECK: Duration = Duration::from_millis(50);

/// Folders and their items.
#[derive(Clone)]
pub struct Files {
    /// Knows what folders hold in all.
    search: Search,
    /// Folders on other PCs.
    pub(crate) far: Far,
}

/// How the rows are ordered and which are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub order: SortOrder,
    /// Divided by when things were last changed.
    pub is_grouped: bool,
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
    /// How `visible` is divided. Empty when it is not.
    pub groups: Vec<Group>,
    pub filtered_out: usize,
    /// What the folders hold in all, by name, as far as the index knows. Their items have the size too.
    pub sizes: FolderSizes,
    /// The filter text cannot be used yet. These rows follow the last good one.
    pub is_filter_bad: bool,
    pub is_loading: bool,
    /// Another PC has not answered yet. These are the rows from the last time.
    pub is_last_known: bool,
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
    /// "Today" has become "Yesterday".
    NewDay,
    Update(Update),
    Sizes(FolderSizes),
    WatchEnded(&'static str),
    Stop,
}

impl Files {
    pub(crate) fn new(search: &Search) -> Self {
        Self { search: search.clone(), far: Far::default() }
    }

    /// Lists a folder or the Recycle Bin and keeps sending rows until one of the two is dropped.
    pub fn open(&self, place: &Place, look: Look) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
        let (ask, messages) = mpsc::channel();
        let (place, updates, sizes) = (place.clone(), ask.clone(), ask.clone());
        let (search, far) = (self.search.clone(), self.far.clone());
        let running = Running::start("folder", move |events, cancel| {
            let cost = Arc::new(AtomicU64::new(0));
            // Its own, because a network drive is let go while the page stays open.
            let watching = Cancel::default();
            let far = matches!(&place, Place::Folder(folder) if is_far(folder)).then_some(far);
            let mut folder = Folder {
                place: place.clone(),
                look: Look::default(),
                rows: Rows::default(),
                sorted: Vec::new(),
                filter: Filter::default(),
                waiting: VecDeque::new(),
                cost: cost.clone(),
                far: far.clone(),
                messages,
                events,
                cancel,
            };
            folder.set_look(look);
            folder.show_last_known();
            let watched = match &place {
                Place::Folder(path) if server_name(path).is_none() => {
                    watch(path, updates, cost, far.as_ref(), &watching, cancel, &mut || folder.look_meanwhile())
                }
                // Nothing tells us about what a whole PC shares, so there is nothing to miss either.
                _ => Ok(true),
            };
            let add_up = |folder: &Path| follow_sizes(&search, folder, &sizes, cancel);
            let failed = watched.and_then(|is_watched| folder.run(is_watched, &add_up)).err();
            watching.stop();
            if let Some(code) = failed {
                let code = if far.is_some() && code == "access_denied" { "sign_in" } else { code };
                events.send(FolderEvent::Failed { code, above: above(&place, code) });
            }
        })?;
        Ok((running, OpenFolder(ask)))
    }

    /// Seconds to add to world time for the user's clock.
    pub fn clock_offset(&self) -> i64 {
        clock_offset()
    }
}

fn clock_offset() -> i64 {
    let midnight = start_of_today().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let behind = (midnight % DAY) as i64;
    // Midnight alone cannot tell 11 hours behind from 13 ahead. Far more people live ahead.
    if behind < 11 * 60 * 60 { -behind } else { DAY as i64 - behind }
}

/// Adds up the folders on a thread of its own. Without a thread they only have no size.
fn follow_sizes(search: &Search, folder: &Path, messages: &Sender<Message>, cancel: &Cancel) {
    let (search, folder, messages, cancel) = (search.clone(), folder.to_owned(), messages.clone(), cancel.clone());
    let work = move || follow(&search, &folder, &cancel, &|sizes| messages.send(Message::Sizes(sizes)).is_ok());
    let _ = thread::Builder::new().name("folder sizes".into()).spawn(work);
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

/// Follows `folder` on a thread of its own until `watching` is stopped. Returns once no change can be missed, false if
/// it cannot be followed, and an error when another PC does not answer. `cost` is how many milliseconds the last change
/// took to show.
fn watch(
    folder: &Path,
    updates: Sender<Message>,
    cost: Arc<AtomicU64>,
    far: Option<&Far>,
    watching: &Cancel,
    cancel: &Cancel,
    meanwhile: &mut dyn FnMut(),
) -> Result<bool, &'static str> {
    let (ready, wait) = mpsc::channel();
    let Ok(stop) = watching.signal() else { return Ok(false) };
    let again = updates.clone();
    let alive = far.map(|far| far.watches(folder, watching, move || _ = again.send(Message::WatchEnded("network"))));
    let folder = folder.to_owned();
    let thread = thread::Builder::new().name("folder watch".into()).spawn(move || {
        let watch = FolderWatch::open(&folder);
        // Failed sends below mean the folder was closed.
        let _ = ready.send(watch.is_ok());
        let Ok(watch) = watch else { return };
        let rest = || Duration::from_millis(cost.load(Ordering::Relaxed)) * SHARE;
        let ended = watch.run(&stop, &rest, &mut |update| _ = updates.send(Message::Update(update)));
        drop(alive);
        if let Err(error) = ended {
            let _ = updates.send(Message::WatchEnded(error.code()));
        }
    });
    if thread.is_err() {
        return Ok(false);
    }
    if far.is_none() {
        return Ok(wait.recv().unwrap_or(false));
    }
    let started = Instant::now();
    while !cancel.is_stopped() {
        match wait.recv_timeout(CHECK) {
            Err(RecvTimeoutError::Timeout) if started.elapsed() < FAR_LIMIT => meanwhile(),
            Err(RecvTimeoutError::Timeout) => {
                let silent = FolderError::TimedOut.code();
                Job::start(events::FOLDER_OPEN).failed(silent);
                return Err(silent);
            }
            answer => return Ok(answer.unwrap_or(false)),
        }
    }
    Ok(false)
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
    /// Milliseconds the last change took.
    cost: Arc<AtomicU64>,
    /// Only for a folder on another PC.
    far: Option<Far>,
    messages: Receiver<Message>,
    events: &'a Events<FolderEvent>,
    cancel: &'a Cancel,
}

impl Folder<'_> {
    /// `add_up` is called once the folder is listed. Its answers come as messages.
    fn run(mut self, is_watched: bool, add_up: &dyn Fn(&Path)) -> Result<(), &'static str> {
        self.first_list()?;
        if let Place::Folder(folder) = &self.place {
            add_up(folder);
        }
        if !is_watched {
            self.events.send(FolderEvent::NotWatched);
        }
        while let Some(message) = self.waiting.pop_front().or_else(|| self.next_message()) {
            match message {
                Message::Look(look) => {
                    self.set_look(look);
                    // Someone who types faster than we filter only needs the last result.
                    self.take_looks();
                    self.send(None);
                }
                Message::NewDay => {
                    self.sort();
                    self.send(None);
                }
                Message::ListAgain | Message::Update(Update::ListAgain) => self.list_again()?,
                Message::Update(Update::Changes(changes)) => {
                    let started = Instant::now();
                    self.change(changes);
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

    /// Waits for the next message. Groups are also made again when a new day starts.
    fn next_message(&self) -> Option<Message> {
        if !self.look.is_grouped {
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
    fn show_last_known(&mut self) {
        let (Some(far), Place::Folder(folder)) = (&self.far, &self.place) else { return };
        // Also without a list: rows that are sent while the other PC is silent are not all there is.
        self.rows.is_loading = true;
        if let Some(items) = far.last_list(folder) {
            self.rows.items = items;
            self.rows.is_last_known = true;
            self.sort();
            self.send(None);
        }
    }

    fn look_meanwhile(&mut self) {
        if self.take_looks() {
            self.send(None);
        }
    }

    /// Keeps the list for the next time. One that was cut short would hide what is there.
    fn remember(&self) {
        if self.cancel.is_stopped() || self.rows.is_last_known {
            return;
        }
        if let (Some(far), Place::Folder(folder)) = (&self.far, &self.place) {
            far.remember(folder, &self.rows.items);
        }
    }

    fn first_list(&mut self) -> Result<(), &'static str> {
        if self.rows.is_last_known {
            return self.list_again();
        }
        self.rows.is_loading = true;
        let mut shown_at = None;
        let (place, cancel) = (self.place.clone(), self.cancel);
        read(&place, cancel, &mut |items, bin| {
            let items_empty = items.is_empty();
            Arc::make_mut(&mut self.rows.items).extend(items);
            Arc::make_mut(&mut self.rows.bin).extend(bin);
            let is_new = !items_empty | self.take_looks();
            if is_new && shown_at.is_none_or(|at: Instant| at.elapsed() >= SHOW_EVERY) {
                self.sort();
                self.send(None);
                shown_at = Some(Instant::now());
            }
        })?;
        self.rows.is_loading = false;
        self.sort();
        self.send(None);
        self.remember();
        Ok(())
    }

    fn list_again(&mut self) -> Result<(), &'static str> {
        let (mut items, mut bin) = (Vec::new(), Vec::new());
        let (place, cancel) = (self.place.clone(), self.cancel);
        read(&place, cancel, &mut |more, more_bin| {
            items.extend(more);
            bin.extend(more_bin);
            self.look_meanwhile();
        })?;
        if self.cancel.is_stopped() {
            return Ok(());
        }
        (self.rows.is_loading, self.rows.is_last_known) = (false, false);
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
        // A file that only grows stays where it is when names give the order.
        let mut is_order_same = self.look.order.by == SortBy::Name && !self.look.is_grouped;
        let sizes = self.rows.sizes.clone();
        for change in changes {
            is_order_same &= matches!(
                &change,
                Change::Changed(item) if found.get(&item.name).is_some_and(|at| items[*at].kind == item.kind)
            );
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
            let item = with_size(item, &sizes);
            let position = position.unwrap_or(items.len());
            found.insert(item.name.clone(), position);
            if position == items.len() { items.push(item) } else { items[position] = item }
        }
        let places = remove_items(items, &gone);
        if !is_order_same {
            self.sort();
        }
        self.send(Some(places));
        self.remember();
    }

    /// Only sizes are other ones, so every item stays where it is unless they give the order.
    fn set_sizes(&mut self, sizes: FolderSizes) {
        let items = Arc::make_mut(&mut self.rows.items);
        for item in items.iter_mut().filter(|item| item.kind == ItemKind::Folder) {
            item.size = sizes.get(&item.name).map_or(0, |total| total.bytes);
        }
        self.rows.sizes = sizes;
        if self.look.order.by == SortBy::Size {
            self.sort();
        }
        self.send(None);
    }

    /// Takes the newest look and keeps everything else for later. True when there was one.
    fn take_looks(&mut self) -> bool {
        let mut is_new = false;
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Look(look) => {
                    self.set_look(look);
                    is_new = true;
                }
                other => self.waiting.push_back(other),
            }
        }
        is_new
    }

    fn set_look(&mut self, look: Look) {
        match Filter::new(&look.filter) {
            Ok(filter) => (self.filter, self.rows.is_filter_bad) = (filter, false),
            Err(_) => self.rows.is_filter_bad = true,
        }
        let is_order_new = (look.order, look.is_grouped) != (self.look.order, self.look.is_grouped);
        self.look = look;
        if is_order_new {
            self.sort();
        }
    }

    fn sort(&mut self) {
        let cancel = self.cancel;
        if let Some(sorted) = sort_items(&self.rows.items, self.look.order, &|| cancel.is_stopped()) {
            self.sorted = sorted;
            if self.look.is_grouped {
                group_items(&self.rows.items, &mut self.sorted, self.look.order, today());
            }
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
        let groups =
            if self.look.is_grouped { groups(&self.rows.items, &filtered.visible, today()) } else { Vec::new() };
        let Filtered { visible, filtered_out } = filtered;
        let rows = Rows { visible, groups, filtered_out, places, ..self.rows.clone() };
        self.events.send(FolderEvent::Rows(rows));
    }
}

/// A folder with what it holds in all.
fn with_size(mut item: Item, sizes: &FolderSizes) -> Item {
    if item.kind == ItemKind::Folder {
        item.size = sizes.get(&item.name).map_or(0, |total| total.bytes);
    }
    item
}

fn today() -> Today {
    Today::new(SystemTime::now(), clock_offset())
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
        Place::Home | Place::Settings | Place::Tool(_) => Ok(()),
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
#[path = "../tests/unit/files.rs"]
mod tests;
