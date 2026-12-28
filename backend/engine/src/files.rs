//! Opens folders, keeps them current, and sorts and filters their items.
//!
//! One thread owns each open folder and sends finished rows. Items, order and filter always
//! come together in one event, so rows can never point into another list.

mod below;
mod below_changes;
mod changes;
mod folder;
mod read;
mod show;
mod watch;

use std::{
    collections::{HashMap, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::AtomicU64,
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, UNIX_EPOCH},
};

use backend_core::{
    items::{Common, Filter, Group, Item, ItemPath, Show, SortBy, SortOrder},
    navigation::{Place, is_remote, server_name},
};
use backend_system::{apps::start_of_today, folders::Update, network::is_far, signal::Signal};

pub use backend_system::{apps::clock_offset_at, dates::full_date};
use below::Reading;
pub use below::{Below, MOST};
use folder::Folder;
use read::{above, is_linux, read};
use watch::watch;

use crate::{
    Cancel, Running,
    archives::{Archives, InArchive},
    far::Far,
    search::Search,
    sizes::{FolderSizes, follow},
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

/// A folder on another PC that cannot be opened in this time does not answer.
const FAR_LIMIT: Duration = Duration::from_secs(20);
/// How often the user's wishes are heard while another PC is silent.
const CHECK: Duration = Duration::from_millis(50);

/// Folders and their items.
#[derive(Clone)]
pub struct Files {
    /// Knows what folders hold in all.
    search: Search,
    archives: Archives,
    /// Folders on other PCs.
    pub(crate) far: Far,
}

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
    /// What the folders hold in all, by name, as far as the index knows. Their items have the size too.
    pub sizes: FolderSizes,
    /// The filter text cannot be used yet. These rows follow the last good one.
    pub is_filter_bad: bool,
    pub is_loading: bool,
    /// Another PC has not answered yet. These are the rows from the last time.
    pub is_last_known: bool,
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
    Sizes(FolderSizes),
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
    pub(crate) fn new(search: &Search, archives: &Archives) -> Self {
        Self { search: search.clone(), archives: archives.clone(), far: Far::default() }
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
        let (place, updates, sizes, own) = (place.clone(), ask.clone(), ask.clone(), ask.clone());
        let (search, archives, far) = (self.search.clone(), self.archives.clone(), self.far.clone());
        let running = Running::start("folder", move |events, cancel| {
            let cost = Arc::new(AtomicU64::new(0));
            // Its own, because a network drive is let go while the page stays open.
            let watching = Cancel::default();
            let far = matches!(&place, Place::Folder(folder) if is_far(folder)).then_some(far);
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
                cost: cost.clone(),
                far: far.clone(),
                watching: watching.clone(),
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
            folder.show_last_known();
            let watched = match &place {
                // A server tells nobody about changes.
                Place::Folder(path) if is_remote(path) => Ok(false),
                Place::Folder(path) if server_name(path).is_none() => {
                    // An archive is a file, so the folder it is in tells when it changes.
                    let archive = archives.split(path);
                    let path = archive.as_ref().and_then(|place| place.file.parent()).unwrap_or(path);
                    watch(path, updates, cost, far.as_ref(), &watching, cancel, &mut || folder.look_meanwhile())
                }
                // Nothing tells us about what a whole PC shares, so there is nothing to miss either.
                _ => Ok(true),
            };
            let add_up = |folder: &Path| follow_sizes(&search, folder, &sizes, cancel);
            let failed = watched.and_then(|is_watched| folder.run(is_watched, &add_up)).err();
            watching.stop();
            if let Some(code) = failed {
                let is_locked_out = far.is_some() && code == "access_denied" && !is_linux(&place);
                let code = if is_locked_out { "sign_in" } else { code };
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

/// Seconds to add to world time for the user's clock.
pub(crate) fn clock_offset() -> i64 {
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

#[cfg(test)]
#[path = "../tests/unit/files.rs"]
mod tests;
