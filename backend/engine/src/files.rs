//! Opens folders, keeps them current, and sorts and filters their items.
//!
//! One thread owns each open folder and sends finished rows. Items, order and filter always
//! come together in one event, so rows can never point into another list.

mod below;
mod below_changes;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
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
        Common, Filter, Filtered, Group, Item, ItemKind, ItemPath, Show, SortBy, SortOrder, Today, fold, group_items,
        groups, remove_items, sort_items,
    },
    logs::{Job, events},
    navigation::{Place, is_remote, nearest_folder},
    settings::View,
};
use backend_system::{
    apps::start_of_today,
    folders::{Change, FolderWatch, Update, list_folder},
    operations::{OperationError, list_recycle_bin},
    signal::Signal,
};

pub use backend_system::dates::full_date;
use below::Reading;
pub use below::{Below, MOST};

use crate::{
    Cancel, Events, Running,
    archives::{Archives, CANCELLED, InArchive},
    remote::places,
    views::{Found, Views},
};

/// While a slow folder loads, its rows are sent again this often.
const SHOW_EVERY: Duration = Duration::from_millis(200);
/// And this many times as rarely as showing takes.
const SHOW_SHARE: u32 = 10;

/// Showing changes may take one part in this many of the time. With 100,000 items it is slow work.
const SHARE: u32 = 20;

/// Putting a changed archive in place of the old one takes no longer than this.
const REPLACED_IN: Duration = Duration::from_secs(3);

const DAY: u64 = 24 * 60 * 60;

/// Folders and their items.
#[derive(Clone)]
pub struct Files(Archives);

/// How the rows are ordered and which are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub order: SortOrder,
    /// Divided by this column.
    pub group: Option<SortBy>,
    /// The groups that show only their title.
    pub folded: Vec<Common>,
    pub show: Show,
    /// What the user typed in the filter bar.
    pub filter: String,
    /// Folders that are open in place, as paths from this one.
    pub open: Vec<PathBuf>,
    /// Everything below this folder is shown in one list.
    pub is_flat: bool,
}

/// Rows that are ready to draw.
#[derive(Clone, Debug, Default)]
pub struct Rows {
    pub items: Arc<Vec<Item>>,
    /// In the Recycle Bin, where each item is and was, and in a list where it is. Empty in a folder.
    pub bin: Arc<Vec<InBin>>,
    /// Positions in `items`, from top to bottom.
    pub visible: Vec<usize>,
    /// How `visible` is divided. Empty when it is not.
    pub groups: Vec<Group>,
    pub filtered_out: usize,
    /// The filter text cannot be used yet. These rows follow the last good one.
    pub is_filter_bad: bool,
    pub is_loading: bool,
    /// Set when the folder is in an archive, or is one.
    pub archive: Option<InArchive>,
    /// Set when the folder itself changed: where each item of the rows before is now.
    pub places: Option<Vec<Option<usize>>>,
    pub below: Below,
}

/// The two places of a deleted item. In a list of items from many folders, both are where the item is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InBin {
    /// Its file inside the bin. This names it when restoring.
    pub path: ItemPath,
    pub original: ItemPath,
}

#[derive(Debug)]
pub enum FolderEvent {
    /// How this folder is shown. Comes before its first rows, which follow it already, and after
    /// [`OpenFolder::find_view`].
    View(Found),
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
pub struct OpenFolder(Sender<Message>, Option<Arc<Signal>>);

enum Message {
    Look(Look),
    StopReading,
    FindView,
    ListAgain,
    /// "Today" has become "Yesterday".
    NewDay,
    Update(Update),
    WatchEnded(&'static str),
    /// Too much happened in the folders inside.
    BelowAgain,
    /// They cannot be followed any more.
    BelowEnded,
    Stop,
}

/// Reads all items of a list and gives them out in parts, each with its place.
pub(crate) type Gather = Box<dyn Fn(&Cancel, OnBatch) -> Result<(), &'static str> + Send>;
pub(crate) type OnBatch<'a> = &'a mut dyn FnMut(Vec<Item>, Vec<InBin>);

impl Files {
    pub(crate) fn new(archives: &Archives) -> Self {
        Self(archives.clone())
    }

    /// Lists a folder or the Recycle Bin and keeps sending rows until one of the two is dropped.
    ///
    /// With `views`, a folder opens with its own view, and `look` only says which items are shown.
    pub fn open(
        &self,
        place: &Place,
        look: Look,
        views: Option<Views>,
    ) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
        self.open_with(place, look, views, None)
    }

    /// The same for a list, whose items `gather` finds. [`OpenFolder::refresh`] asks it again.
    pub(crate) fn open_with(
        &self,
        place: &Place,
        look: Look,
        views: Option<Views>,
        gather: Option<Gather>,
    ) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
        let (ask, messages) = mpsc::channel();
        let (place, updates, own, archives) = (place.clone(), ask.clone(), ask.clone(), self.0.clone());
        let running = Running::start("folder", move |events, cancel| {
            let cost = Arc::new(AtomicU64::new(0));
            let is_watched = match &place {
                // A server tells nobody about changes.
                Place::Folder(folder) if is_remote(folder) => false,
                Place::Folder(folder) => {
                    // An archive is a file, so the folder it is in tells when it changes.
                    let archive = archives.split(folder);
                    let folder = archive.as_ref().and_then(|place| place.file.parent()).unwrap_or(folder);
                    watch(folder, updates, cost.clone(), cancel)
                }
                _ => true,
            };
            let mut folder = Folder {
                place: place.clone(),
                gather,
                archives: archives.clone(),
                look: Look::default(),
                rows: Rows::default(),
                sorted: Vec::new(),
                ranks: Vec::new(),
                filter: Filter::default(),
                waiting: VecDeque::new(),
                cost,
                messages,
                ask: own,
                events,
                cancel,
                views,
                is_view_found: false,
                is_listed: false,
                numbers: HashMap::new(),
                reading: Reading::default(),
                moved: None,
            };
            folder.set_look(look);
            let failed = folder.run(is_watched).err();
            if let Some(code) = failed {
                events.send(FolderEvent::Failed { code, above: above(&place, code, &archives) });
            }
        })?;
        Ok((running, OpenFolder(ask, None)))
    }

    /// Seconds to add to world time for the user's clock.
    pub fn clock_offset(&self) -> i64 {
        clock_offset()
    }
}

/// Lets someone else ask for fresh rows of an open folder.
pub(crate) struct Refresher(Sender<Message>);

impl Refresher {
    /// False when the folder was closed.
    pub fn refresh(&self) -> bool {
        self.0.send(Message::ListAgain).is_ok()
    }
}

pub(crate) fn clock_offset() -> i64 {
    let midnight = start_of_today().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let behind = (midnight % DAY) as i64;
    // Midnight alone cannot tell 11 hours behind from 13 ahead. Far more people live ahead.
    if behind < 11 * 60 * 60 { -behind } else { DAY as i64 - behind }
}

impl OpenFolder {
    pub(crate) fn refresher(&self) -> Refresher {
        Refresher(self.0.clone())
    }

    /// Is set when the folder closes, for someone who watches more than the folder itself.
    pub(crate) fn on_close(&mut self, closed: Arc<Signal>) {
        self.1 = Some(closed);
    }

    /// Orders and filters the rows in another way.
    pub fn look(&self, look: Look) {
        self.send(Message::Look(look));
    }

    /// Looks up the view of the folder again, after it was forgotten or a rule changed.
    pub fn find_view(&self) {
        self.send(Message::FindView);
    }

    /// Stops reading the folders inside this one. What is here already stays.
    pub fn stop_reading(&self) {
        self.send(Message::StopReading);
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
        if let Some(closed) = &self.1 {
            closed.set();
        }
    }
}

/// Follows `folder` on a thread of its own. Returns once no change can be missed, false if it cannot be followed.
/// `cost` is how many milliseconds the last change took to show.
fn watch(folder: &Path, updates: Sender<Message>, cost: Arc<AtomicU64>, cancel: &Cancel) -> bool {
    let (ready, wait) = mpsc::channel();
    let Ok(stop) = cancel.signal() else { return false };
    let folder = folder.to_owned();
    let thread = thread::Builder::new().name("folder watch".into()).spawn(move || {
        let watch = FolderWatch::open(&folder);
        // Failed sends below mean the folder was closed.
        let _ = ready.send(watch.is_ok());
        let Ok(watch) = watch else { return };
        let rest = || Duration::from_millis(cost.load(Ordering::Relaxed)) * SHARE;
        let ended = watch.run(&stop, &rest, &mut |update| _ = updates.send(Message::Update(update)));
        if let Err(error) = ended {
            let _ = updates.send(Message::WatchEnded(error.code()));
        }
    });
    thread.is_ok() && wait.recv().unwrap_or(false)
}

struct Folder<'a> {
    place: Place,
    gather: Option<Gather>,
    archives: Archives,
    look: Look,
    /// What was sent last, without `places`.
    rows: Rows,
    sorted: Vec<usize>,
    /// The group of each item. Empty when the folder is not divided.
    ranks: Vec<i64>,
    /// The last text that could be used.
    filter: Filter,
    /// Changes that came while the folder was being read.
    waiting: VecDeque<Message>,
    /// Milliseconds the last change took.
    cost: Arc<AtomicU64>,
    messages: Receiver<Message>,
    ask: Sender<Message>,
    events: &'a Events<FolderEvent>,
    cancel: &'a Cancel,
    views: Option<Views>,
    is_view_found: bool,
    /// The folder itself has been read. Folders inside it come after that.
    is_listed: bool,
    /// The position of each folder in `rows.below.folders`.
    numbers: HashMap<PathBuf, u32>,
    reading: Reading,
    /// Where the items of the last rows are now, when some were taken out since.
    moved: Option<Vec<Option<usize>>>,
}

impl Folder<'_> {
    fn today(&self) -> Today {
        let today = Today::new(SystemTime::now(), clock_offset());
        if self.place == Place::Photos { today.in_months() } else { today }
    }

    fn run(mut self, is_watched: bool) -> Result<(), &'static str> {
        self.first_list()?;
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
    fn next_message(&self) -> Option<Message> {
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

    fn first_list(&mut self) -> Result<(), &'static str> {
        self.rows.is_loading = true;
        let mut shown_at = None;
        // What went into the list since it was last shown.
        let mut cost = Duration::ZERO;
        let (place, gather, cancel) = (self.place.clone(), self.gather.take(), self.cancel);
        let archives = self.archives.clone();
        let listed = read(&place, gather.as_ref(), &archives, cancel, &mut |items, bin| {
            let started = Instant::now();
            Arc::make_mut(&mut self.rows.items).extend(items);
            Arc::make_mut(&mut self.rows.bin).extend(bin);
            self.find_view();
            self.take_looks();
            // A long list that comes slowly must not be sorted for most of the time.
            let is_due = shown_at.is_none_or(|at: Instant| at.elapsed() >= SHOW_EVERY.max(cost * SHOW_SHARE));
            if is_due {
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
        Ok(())
    }

    /// Takes over the view of this folder, once, when its first items say what is inside.
    fn find_view(&mut self) {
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

    fn list_again(&mut self) -> Result<(), &'static str> {
        self.wait_for_archive();
        let (mut items, mut bin) = (Vec::new(), Vec::new());
        self.rows.archive =
            read(&self.place, self.gather.as_ref(), &self.archives, self.cancel, &mut |more, more_bin| {
                items.extend(more);
                bin.extend(more_bin);
            })?;
        if self.cancel.is_stopped() {
            return Ok(());
        }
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
    fn wait_for_archive(&self) {
        let (Place::Folder(folder), true) = (&self.place, self.rows.archive.is_some()) else { return };
        let started = Instant::now();
        let is_away = || self.archives.split(folder).is_none();
        while is_away() && started.elapsed() < REPLACED_IN && !self.cancel.is_stopped() {
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Names may repeat here, so items are told apart by where they are now.
    fn replace_gathered(&mut self, items: Vec<Item>, bin: Vec<InBin>) {
        let now: HashSet<&Path> = bin.iter().map(|item| item.path.as_path()).collect();
        let mut old = Arc::unwrap_or_clone(std::mem::take(&mut self.rows.bin));
        let gone: Vec<usize> = (0..old.len()).filter(|&item| !now.contains(old[item].path.as_path())).collect();
        old.retain(|item| now.contains(item.path.as_path()));
        let known: HashMap<ItemPath, usize> =
            old.iter().enumerate().map(|(at, item)| (item.path.clone(), at)).collect();
        let list = Arc::make_mut(&mut self.rows.items);
        let places = remove_items(list, &gone);
        for (item, place) in items.into_iter().zip(bin) {
            match known.get(&place.path) {
                Some(&at) => list[at] = item,
                None => {
                    list.push(item);
                    old.push(place);
                }
            }
        }
        self.rows.bin = Arc::new(old);
        self.sort();
        self.send(Some(places));
    }

    /// Each change with the position of its folder in `rows.below.folders`.
    fn change(&mut self, changes: Vec<(u32, Change)>) {
        let mut asked = HashSet::new();
        for (folder, change) in &changes {
            match change {
                Change::Added(item) | Change::Changed(item) | Change::Replaced(item) => {
                    _ = asked.insert((*folder, item.name.as_str()));
                }
                Change::Renamed { from, to } => {
                    asked.extend([(*folder, from.as_str()), (*folder, to.name.as_str())]);
                }
                Change::Removed(name) => _ = asked.insert((*folder, name.as_str())),
            }
        }
        // Folders inside that are gone under their name, and those that are new.
        let (mut gone_folders, mut new_folders) = (HashSet::new(), Vec::new());
        let below = &self.rows.below;
        let path = |folder: u32, name: &str| below.folders.get(folder as usize).map(|folder| folder.join(name));
        let items = Arc::make_mut(&mut self.rows.items);
        let count = items.len();
        let mut found: HashMap<(u32, String), usize> = HashMap::new();
        for (position, item) in items.iter().enumerate() {
            let folder = below.at(position);
            if asked.contains(&(folder, item.name.as_str())) {
                found.insert((folder, item.name.clone()), position);
            }
        }
        let mut gone = Vec::new();
        // A file that only grows stays where it is when names give the order.
        let mut is_order_same = self.look.order.by == SortBy::Name && self.look.group.is_none();
        let mut within = Vec::new();
        for (folder, change) in changes {
            is_order_same &= matches!(
                &change,
                Change::Changed(item) if found.get(&(folder, item.name.clone())).is_some_and(|at| items[*at].kind == item.kind)
            );
            let (item, position) = match change {
                Change::Removed(name) => {
                    gone_folders.extend(path(folder, &name));
                    gone.extend(found.remove(&(folder, name)));
                    continue;
                }
                Change::Added(item) | Change::Changed(item) => {
                    let position = found.get(&(folder, item.name.clone())).copied();
                    (item, position)
                }
                Change::Replaced(item) => {
                    // Whatever is inside it now belongs to another folder.
                    gone_folders.extend(path(folder, &item.name));
                    gone.extend(found.remove(&(folder, item.name.clone())));
                    (item, None)
                }
                // The row stays the same row, so it stays selected.
                Change::Renamed { from, to } => {
                    gone_folders.extend(path(folder, &from));
                    let replaced = found.get(&(folder, to.name.clone())).copied();
                    let position = found.remove(&(folder, from));
                    if position.is_some() {
                        gone.extend(replaced);
                    }
                    (to, position.or(replaced))
                }
            };
            let position = position.unwrap_or(items.len());
            found.insert((folder, item.name.clone()), position);
            if item.kind == ItemKind::Folder {
                new_folders.push((folder, item.name.clone()));
            }
            if position == items.len() {
                items.push(item);
                within.push(folder);
            } else {
                items[position] = item;
            }
        }
        self.add_within(&within);
        // Also when nothing is gone: these rows are the old ones, and not a new list.
        self.moved.get_or_insert_with(|| (0..count).map(Some).collect());
        self.remove(&gone);
        self.folders_changed(&gone_folders, &new_folders);
        if !is_order_same {
            self.sort();
        }
        self.send(None);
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
        let is_order_new = (look.order, look.group) != (self.look.order, self.look.group);
        self.look = look;
        // While the folder itself is being read, those inside wait.
        if self.is_listed && self.show_below(&self.look.open.clone(), self.look.is_flat) {
            self.sort();
        } else if is_order_new && !self.rows.items.is_empty() {
            let job = Job::start(events::VIEW_ARRANGE);
            self.sort();
            job.done(Some(self.sorted.len() as u64));
        }
    }

    fn sort(&mut self) {
        let (cancel, today) = (self.cancel, self.today());
        if let Some(sorted) = sort_items(&self.rows.items, self.look.order, &|| cancel.is_stopped()) {
            self.sorted = sorted;
            self.ranks = match self.look.group {
                Some(by) => group_items(&self.rows.items, &mut self.sorted, by, self.look.order, today),
                None => Vec::new(),
            };
            self.put_below();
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
        let Filtered { mut visible, filtered_out } = filtered;
        self.hide_below_hidden(&mut visible);
        let places = places.or_else(|| self.moved.take());
        let mut groups = match self.look.group {
            Some(by) => groups(&self.rows.items, &visible, by, &self.ranks, self.today()),
            None => Vec::new(),
        };
        fold(&mut groups, &mut visible, &self.look.folded);
        let rows = Rows { visible, groups, filtered_out, places, ..self.rows.clone() };
        self.events.send(FolderEvent::Rows(rows));
    }
}

/// Changes in the open folder itself.
fn in_top(changes: Vec<Change>) -> Vec<(u32, Change)> {
    changes.into_iter().map(|change| (0, change)).collect()
}

fn above(place: &Place, code: &str, archives: &Archives) -> Option<ItemPath> {
    match place {
        Place::Folder(folder) if code == "not_found" => nearest_folder(folder.parent()?, |folder| {
            places::is_folder(folder) || archives.is_folder(folder, &|| false)
        }),
        _ => None,
    }
}

/// Reads all of `place` and gives it to `on_batch` in parts. Says so when it is in an archive.
fn read(
    place: &Place,
    gather: Option<&Gather>,
    archives: &Archives,
    cancel: &Cancel,
    on_batch: OnBatch,
) -> Result<Option<InArchive>, &'static str> {
    let stopped = || cancel.is_stopped();
    if let Some(gather) = gather {
        return gather(cancel, on_batch).map(|()| None);
    }
    match place {
        Place::Home | Place::Settings | Place::Photos | Place::Import => Ok(None),
        Place::Folder(folder) if archives.split(folder).is_some() => {
            let job = Job::start(events::FOLDER_OPEN);
            match archives.list(folder, &stopped) {
                Ok((items, archive)) => {
                    job.done(Some(items.len() as u64));
                    on_batch(items, Vec::new());
                    Ok(Some(archive))
                }
                Err(CANCELLED) => Ok(None),
                Err(code) => {
                    job.failed(code);
                    Err(code)
                }
            }
        }
        Place::Folder(folder) if is_remote(folder) => {
            let job = Job::start(events::REMOTE_OPEN);
            let mut count = 0;
            let listed = places::list(folder, &stopped, &mut |entries| {
                count += entries.len() as u64;
                on_batch(entries.into_iter().map(places::item).collect(), Vec::new());
            });
            match listed {
                Ok(()) => job.done(Some(count)),
                Err(OperationError::Cancelled) => drop(job),
                Err(error) => {
                    job.failed(error.code());
                    return Err(error.code());
                }
            }
            Ok(None)
        }
        Place::Folder(folder) => list_folder(folder, &stopped, &mut |items| on_batch(items, Vec::new()))
            .map(|_| None)
            .map_err(|error| error.code()),
        Place::RecycleBin => list_bin(&stopped, on_batch).map(|()| None),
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
