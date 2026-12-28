//! Copies, moves, deletes and renames, with undo.
//!
//! `core::operations` decides, `system::operations` does the work, and this part joins them. Every step goes
//! the same way: save it in the journal, do it, mark how it ended.

mod adding;
mod admin;
mod again;
mod ask;
#[cfg(test)]
#[path = "../../tests/unit/operations/awkward.rs"]
mod awkward_tests;
mod bin;
mod burn;
#[cfg(test)]
#[path = "../../tests/unit/operations/burn.rs"]
mod burn_tests;
pub(crate) mod camera;
mod check;
mod claims;
mod copies;
mod delete;
mod edit;
#[cfg(test)]
#[path = "../../tests/unit/operations/edit.rs"]
mod edit_tests;
mod holders;
pub(crate) mod import;
#[cfg(test)]
#[path = "../../tests/unit/operations/import.rs"]
mod import_tests;
mod journal;
#[cfg(test)]
#[path = "../../tests/unit/operations/kill.rs"]
mod kill_tests;
#[cfg(test)]
#[path = "../../tests/unit/operations/log.rs"]
mod log_tests;
pub(crate) mod look;
mod make;
mod new_names;
mod packed;
mod pictures;
mod reading;
mod remote;
#[cfg(test)]
#[path = "../../tests/unit/operations/remote.rs"]
mod remote_tests;
mod rename_many;
mod rename_packed;
mod repack;
mod rest;
mod save;
mod seen;
mod settle;
#[cfg(test)]
#[path = "../../tests/unit/operations/settle.rs"]
mod settle_tests;
mod sort;
mod split;
mod sync;
mod talk;
#[cfg(test)]
#[path = "../../tests/unit/operations/test_place.rs"]
pub(crate) mod test_place;
#[cfg(test)]
#[path = "../../tests/unit/operations.rs"]
mod tests;
mod transfer;
#[cfg(test)]
#[path = "../../tests/unit/operations/trouble.rs"]
mod trouble_tests;
mod turns;
mod undo;
#[cfg(test)]
#[path = "../../tests/unit/operations/undo.rs"]
mod undo_tests;
mod used;
mod windows;
mod work;

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Sender, channel},
    },
    time::Duration,
};

use backend_core::operations::download::Download;
use backend_core::{
    items::{ItemKind, ItemPath},
    logs,
    navigation::is_remote,
    operations::{
        LinkKind,
        conflicts::{Answer, Conflict},
        danger::Danger,
        edits::Field,
        journal::{HistoryEntry, OperationId},
        pictures::PictureChange,
        queue::Claims,
        rename_many::NewName,
        sync::Change,
        undo::UndoProblem,
    },
    store::sync::Folders,
};
pub use backend_system::operations::Care;
use backend_system::{operations::has_recycle_bin, shell::Template};
use plugin_api::AdminHelper;

use crate::{
    Cancel, Running, Shared,
    archives::{Archives, How, Password},
    organise::Organise,
};
pub use admin::{AdminQuestion, AdminTask, TakenRights, as_admin};
pub use again::{delete_for_good, leave, retry};
pub use camera::{Import, Phone, PhoneItem, Source, What};
pub use check::Trouble;
pub use holders::{Holder, LetGo};
pub(crate) use look::{drive_is_there, is_cloud_only, is_gone, is_identical, protected_places, real, without_nested};
pub use new_names::{NewLine, NewNames, NewNamesEvent, RenameList, ToRename};
pub use rename_many::NAMES_CLASH;
use settle::Settled;
use talk::Talk;
use turns::{InLine, Turns};
pub use undo::{next_redo, next_undo};
use used::Used;
use work::Worker;

/// What reading the items would download. With a folder, they move there.
type Weigh = fn(&[ItemPath], Option<&Path>, &dyn Fn() -> bool) -> Download;

/// Everything that changes files. Nothing else in the app may.
#[derive(Clone)]
pub struct Operations {
    pub(crate) shared: Shared,
    archives: Archives,
    turns: Turns,
    used: Used,
    settled: Arc<Mutex<Settled>>,
    /// Held while cut off steps are looked at. No job begins before that is done.
    settling: Arc<Mutex<()>>,
    /// Tests turn this off to work as on a USB drive.
    has_bin: fn(&Path) -> bool,
    /// Tests have no cloud, so they make up what it would send.
    pub(crate) downloads: Weigh,
    helper: Arc<AdminHelper>,
    /// Tests keep the notes about rights in their own folder.
    rights_notes: Option<PathBuf>,
    /// Tests collect files for a disc in their own folder.
    burn_folder: Option<PathBuf>,
}

/// One thing to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    Copy {
        items: Vec<ItemPath>,
        to: ItemPath,
    },
    Move {
        items: Vec<ItemPath>,
        to: ItemPath,
    },
    /// Items that failed before, each with its full new path.
    Again {
        items: Vec<(ItemPath, ItemPath)>,
        moving: bool,
    },
    Rename {
        item: ItemPath,
        name: String,
    },
    /// All or none: a name that cannot be given stops the others before anything has changed.
    RenameMany(Vec<NewName>),
    /// Makes an empty item called `name`, or with a number when that is taken.
    New {
        inside: ItemPath,
        name: String,
        kind: ItemKind,
    },
    /// Makes a file with this content, such as a copied picture. When the name is taken, it gets a number.
    Save {
        inside: ItemPath,
        name: String,
        content: Arc<[u8]>,
    },
    /// Makes a link in the folder `to` for each item.
    Link {
        items: Vec<ItemPath>,
        to: ItemPath,
        kind: LinkKind,
    },
    /// Puts items of one folder into a new folder there.
    Gather {
        items: Vec<ItemPath>,
        name: String,
    },
    /// New files beside the old ones, or in their place. The old ones go to the Recycle Bin then.
    Pictures {
        items: Vec<ItemPath>,
        change: PictureChange,
        replace: bool,
    },
    /// Writes parts of `size` bytes beside a file, with its checksum.
    Split {
        item: ItemPath,
        size: u64,
    },
    /// Makes the whole file again, beside its first part.
    Join(ItemPath),
    /// Files with their full new paths, as rules want it. Missing folders are made.
    Sort(Vec<(ItemPath, ItemPath)>),
    /// Gives a folder that was just made its name, and makes the folders after the first inside it.
    Nest {
        folder: ItemPath,
        names: Vec<String>,
    },
    /// Makes a file from one of [`crate::Shell::templates`]. `name` is without the ending.
    NewFrom {
        inside: ItemPath,
        name: String,
        template: Template,
    },
    Delete {
        items: Vec<ItemPath>,
        forever: bool,
        /// Ask also when it only goes to the Recycle Bin.
        ask: bool,
    },
    /// Makes two folders the same, just as the user has seen it in the plan.
    Sync {
        folders: Folders,
        changes: Vec<Change>,
    },
    /// Of files with the same content, one that stays and those that go. Each is compared again before.
    DeleteCopies {
        copies: Vec<(ItemPath, Vec<ItemPath>)>,
        forever: bool,
    },
    /// Gives every item the same new values. An item that has one already keeps it.
    Edit {
        items: Vec<ItemPath>,
        changes: Vec<(Field, Option<String>)>,
        /// Also everything inside folders.
        inside: bool,
    },
    /// Items of the Recycle Bin, by their file inside the bin.
    Restore(Vec<ItemPath>),
    /// Copies from a camera or a phone.
    Import(Import),
    /// Of one drive, such as `C:\`, or of all.
    EmptyRecycleBin(Option<ItemPath>),
    /// Files on servers. Programs on this PC get a copy that can only be read.
    Open(Vec<ItemPath>),
    /// The given entry of the history, or the newest one.
    Undo(Option<OperationId>),
    Redo(Option<OperationId>),
    /// Clears the undo history. No file is touched.
    ForgetHistory,
    /// Unpacks each archive into the folder `to`.
    Extract {
        archives: Vec<ItemPath>,
        to: ItemPath,
        layout: Layout,
    },
    /// Makes the new archive `to`.
    Pack {
        items: Vec<ItemPath>,
        to: ItemPath,
        how: How,
    },
    /// Copies items to the folder where Windows collects them for a disc. Those that are there already stay as they are.
    /// [`crate::drives::Drives::burn`] goes on from there.
    Burn(Vec<ItemPath>),
    /// Reads everything in archives, to find out whether it is complete.
    Test(Vec<ItemPath>),
    /// Takes items of an archive out for a while. [`Summary::fetched`] says where they are.
    Fetch {
        items: Vec<ItemPath>,
        reason: Fetched,
    },
    /// With admin rights. It always asks first.
    Admin(AdminTask),
}

/// What items are taken out of an archive for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetched {
    /// To open them in another app, which must not save its changes there.
    Open,
    Clipboard,
    Drag,
}

/// Where the content of an archive goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Straight into the folder.
    Here,
    /// Into a new folder with the name of the archive.
    Folder,
    /// Like `Here` when it is one item, and like `Folder` when it is more.
    Smart,
}

/// What a job tells the window.
#[derive(Clone, Debug)]
pub enum Event {
    /// Other work has to finish first.
    Waiting,
    Progress(Progress),
    /// Something to ask the user. Answer with [`Job::reply`]. Other files go on meanwhile.
    Ask(Question),
    /// Items that did not work. The rest goes on.
    Failed(Vec<Failure>),
    /// Always the last event.
    Finished(Summary),
}

/// How far a job is. Items count everything inside folders too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Bytes in a second, over the last few seconds.
    pub speed: u64,
    pub left: Option<Duration>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    /// Two items want one name. Answer with [`Reply::Conflict`].
    Conflict {
        conflict: Conflict,
        /// Open questions, with this one.
        waiting: usize,
        /// Replacing cannot be undone here, because the place has no Recycle Bin.
        for_good: bool,
    },
    Delete(DeleteQuestion),
    /// The files are only online, and reading them brings all of this here.
    Download(Download),
    /// Some of it will not work. Yes does the rest.
    Trouble(Trouble),
    /// Of one drive, or of all.
    EmptyRecycleBin(Option<ItemPath>),
    Admin(Box<AdminQuestion>),
    /// `Changed` or `FolderMissing`, for `count` items such as `example`.
    Undo {
        problem: UndoProblem,
        count: usize,
        example: ItemPath,
    },
    /// Answer with [`Reply::Password`]. `wrong` when the last one did not fit.
    Password {
        archive: ItemPath,
        wrong: bool,
    },
    /// It becomes so large that it may only be made to fill the drive.
    LargeArchive {
        archive: ItemPath,
    },
}

/// A delete that needs a clear yes. With `dangers`, ask twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteQuestion {
    pub example: ItemPath,
    /// The items that were chosen.
    pub chosen: usize,
    /// All items, with everything inside folders.
    pub count: u64,
    pub bytes: u64,
    /// False when there is more than was counted.
    pub counted_all: bool,
    pub permanent: bool,
    /// Permanent only because the place has no Recycle Bin.
    pub no_bin: bool,
    pub dangers: Vec<Danger>,
}

/// The user's answer to a [`Question`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Conflict { answer: Answer, same_for_the_rest: bool },
    Password(Password),
    Yes,
    No,
}

/// One item that did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub path: ItemPath,
    /// Where it should have gone.
    pub to: Option<ItemPath>,
    pub code: &'static str,
}

/// How a job ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub done: usize,
    /// Left alone because the user said so.
    pub skipped: usize,
    /// Left alone because the same content was there already.
    pub identical: usize,
    pub failed: usize,
    /// Undo steps that were for good and cannot go back.
    pub cannot_undo: usize,
    pub cancelled: bool,
    /// Why the whole job ended early or never began.
    pub problem: Option<&'static str>,
    /// The work is done, but undo may not know all of it.
    pub history_problem: Option<&'static str>,
    /// The parts were joined, but no checksum was there to compare with.
    pub unchecked: bool,
    /// The new file or folder, to select it.
    pub made: Option<ItemPath>,
    /// What came new into the folder of a copy, move or link, by where it is now.
    pub placed: Vec<ItemPath>,
    /// The entry that Undo or Redo worked on. Trying again must not take another one.
    pub reversed: Option<OperationId>,
    /// Files in archives that were found to be complete.
    pub tested: Option<u64>,
    /// Where the items of [`Task::Fetch`] are now, in the same order.
    pub fetched: Vec<ItemPath>,
}

/// The undo history and what the user must be told about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    /// Newest first.
    pub entries: Vec<HistoryEntry>,
    /// The history was damaged and starts again. The old file is kept here. Said once.
    pub damaged_copy: Option<PathBuf>,
    /// Items that were cut off when the app was closed last time. Said once.
    pub unfinished: usize,
    /// Goes on with those of them that were copied or moved. Given up with [`leave`].
    pub cut_off: Vec<Task>,
}

/// The window's side of one operation. Dropping it cancels the work.
pub struct Job {
    running: Running<Event>,
    replies: Sender<Reply>,
    stop: Cancel,
    place: InLine,
}

impl Job {
    /// The next event, or `None` after [`Event::Finished`].
    pub async fn next(&self) -> Option<Event> {
        self.running.next().await
    }

    /// Like [`Self::next`], for tests. Never call it from the window.
    pub fn next_blocking(&self) -> Option<Event> {
        self.running.next_blocking()
    }

    /// Answers the last question.
    pub fn reply(&self, reply: Reply) {
        // The job may have ended meanwhile. Then the answer changes nothing.
        let _ = self.replies.send(reply);
    }

    /// Lets the work stand still, or go on. The file it is at waits halfway, and other work gets its drive.
    pub fn pause(&self, paused: bool) {
        self.place.pause(paused);
    }

    /// Puts waiting work in front of the others, except those that need the same files.
    pub fn go_first(&self) {
        self.place.go_first();
    }

    /// Stops the work, and still tells how it ended.
    pub fn stop(&self) {
        self.stop.stop();
        // Wakes a job that waits for an answer. It looks at `stop` first, so the answer itself does not count.
        let _ = self.replies.send(Reply::No);
    }
}

impl Operations {
    pub(crate) fn new(shared: &Shared, archives: &Archives) -> Self {
        let has_bin = |path: &Path| !is_remote(path) && has_recycle_bin(path);
        Self {
            shared: shared.clone(),
            archives: archives.clone(),
            turns: Turns::default(),
            used: Used::default(),
            settled: Arc::default(),
            settling: Arc::default(),
            has_bin,
            downloads: crate::cloud::weigh,
            helper: Arc::default(),
            rights_notes: None,
            burn_folder: None,
        }
    }

    /// Like [`Self::start_with`], for work that copies nothing or needs no more care than usual.
    pub fn start(&self, task: Task) -> io::Result<Job> {
        self.start_with(task, Care::default())
    }

    /// Does `task` as soon as no earlier one needs the same files or the same slow drive.
    pub fn start_with(&self, task: Task, care: Care) -> io::Result<Job> {
        let (replies, inbox) = channel();
        let stop = Cancel::default();
        let (this, worker_stop, turn) = (self.clone(), stop.clone(), self.turns.join());
        let using = self.use_drives(&task);
        let place = turn.place();
        stop.on_stop(turn.waker());
        let running = Running::start("operation", move |events, cancel| {
            let _using = using;
            cancel.on_stop(turn.waker());
            let talk = Talk::new(events, cancel, worker_stop, inbox);
            Worker::new(&this, &talk, turn, care).run(task);
        })
        .inspect_err(|_| logs::Job::start(logs::events::OPERATION_RUN).failed("failed"))?;
        Ok(Job { running, replies, stop, place })
    }

    /// A place behind all work that was started. Nothing that is started later begins before it is dropped.
    pub(crate) fn join_line(&self) -> turns::Turn {
        let turn = self.turns.join();
        turn.claim(Claims::everything());
        turn
    }

    /// Items for a batch rename, on this PC, on a server or in an archive.
    pub fn rename_list(&self, items: Vec<ToRename>) -> RenameList {
        RenameList::new(&self.archives, items)
    }

    /// Why files in `folder` cannot be opened like others: it is on a server or in an archive.
    pub(crate) fn why_not_on_disk(&self, folder: &Path) -> Option<&'static str> {
        if is_remote(folder) {
            return Some("not_local");
        }
        self.archives.split(folder).map(|_| "in_archive")
    }

    /// The newest `limit` entries, or the reason they cannot be read. Sends one answer.
    pub fn history(&self, limit: usize) -> io::Result<Running<Result<History, &'static str>>> {
        let this = self.clone();
        Running::start("history", move |events, _| {
            events.send(this.read_history(limit));
        })
    }

    /// The journal moved tags and notes along with their items.
    fn marks_moved(&self) {
        Organise::new(&self.shared).work_ended();
    }

    fn settled(&self) -> std::sync::MutexGuard<'_, Settled> {
        self.settled.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
