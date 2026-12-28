//! Work that needs admin rights. `plugins/admin-helper` does it, after our question and the one of Windows.
//!
//! None of it is in the undo history, because undo would need admin rights too. The question says so.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{self, events},
    navigation::is_remote,
    operations::{
        admin::{AdminWork, Carry, MOST_ITEMS, RightsNote, Seen, belongs_to_windows, must_stay},
        danger::{Danger, DeleteRequest, ProtectedPlaces, check_delete},
    },
};
use backend_system::{
    folders::{Held, admin_folder},
    operations::{OperationError, Progress},
};
use plugin_api::PluginError;

use super::{Failure, Operations, Question, Reply, Task, look, work::Worker};
use crate::{Running, archives::may_be_inside};

const NEEDS_RIGHTS: &str = "access_denied";
const NOT_LOCAL: &str = "not_local";
const WINDOWS_FOLDER: &str = "windows_folder";
/// More is left for the helper to refuse, and this only for reading back.
const LARGEST_NOTE: u64 = 64 * 1024 * 1024;

/// What can be done with admin rights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdminTask {
    /// Each item with its full new path. Also gives new names.
    Carry {
        items: Vec<(ItemPath, ItemPath)>,
        moving: bool,
    },
    /// For good.
    Delete(Vec<ItemPath>),
    New {
        inside: ItemPath,
        name: String,
        kind: ItemKind,
    },
    /// Makes the user the owner of an item and everything in it.
    TakeOwnership(ItemPath),
    /// Undoes one of [`Operations::taken`].
    GiveBack(TakenRights),
}

/// Something the user took ownership of, and can give back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenRights {
    pub number: u64,
    pub path: ItemPath,
    pub when: SystemTime,
}

/// Asked before Windows asks. Only taking ownership can be taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminQuestion {
    pub task: AdminTask,
    /// All items, with everything inside folders.
    pub count: u64,
    pub bytes: u64,
    /// False when there is more that the user may not see.
    pub counted_all: bool,
    /// Files that are lost because new ones take their place.
    pub replaces: usize,
    /// When not empty, ask twice.
    pub dangers: Vec<Danger>,
}

/// The same work with admin rights, for the items that Windows refused. `None` when that cannot help.
pub fn as_admin(task: &Task, failures: &[Failure]) -> Option<Task> {
    let refused: Vec<&Failure> = failures.iter().filter(|failure| failure.code == NEEDS_RIGHTS).collect();
    let first = refused.first()?;
    // The helper works with files on the disk. Going by the names is quick enough for the window.
    let is_elsewhere = |path: &Path| is_remote(path) || path.parent().is_some_and(may_be_inside);
    if refused.iter().any(|failure| is_elsewhere(&failure.path) || failure.to.as_deref().is_some_and(is_elsewhere)) {
        return None;
    }
    let pairs = |moving| {
        let items: Option<Vec<_>> =
            refused.iter().map(|failure| Some((failure.path.clone(), failure.to.clone()?))).collect();
        Some(AdminTask::Carry { items: items?, moving })
    };
    let work = match task {
        Task::Copy { .. } | Task::Burn(_) => pairs(false)?,
        Task::Move { .. } | Task::Rename { .. } => pairs(true)?,
        Task::Again { moving, .. } => pairs(*moving)?,
        Task::Delete { .. } => AdminTask::Delete(refused.iter().map(|failure| failure.path.clone()).collect()),
        Task::New { inside, kind, .. } => {
            AdminTask::New { inside: inside.clone(), name: first.path.file_name()?.to_str()?.into(), kind: *kind }
        }
        _ => return None,
    };
    Some(Task::Admin(work))
}

/// The job for the helper, and which item each part of its answer is about.
struct Plan {
    work: AdminWork,
    items: Vec<(ItemPath, Option<ItemPath>)>,
    question: AdminQuestion,
}

impl Worker<'_> {
    pub fn admin(&mut self, task: AdminTask) {
        if !self.operations.helper.is_there() {
            return self.refuse(PluginError::Missing.code());
        }
        let plan = match self.plan_admin(task) {
            Ok(plan) => plan,
            Err(code) => return self.refuse(code),
        };
        // How everything looks was written down before the question, so what changes from here on is noticed.
        let made = matches!(plan.work, AdminWork::New { .. }).then(|| plan.items[0].0.clone());
        let (items, bytes) = (plan.question.count, plan.question.bytes);
        if self.ask(Question::Admin(plan.question.into())) != Some(Reply::Yes) {
            return;
        }
        let job = logs::Job::start(events::ADMIN_RUN);
        let (talk, hold) = (self.talk, self.hold(false));
        let result = self.operations.helper.run(plan.work, &mut |done| {
            // The helper may see more than we could count.
            talk.progress(&Progress {
                items_done: done.items,
                items_total: items.max(done.items),
                bytes_done: done.bytes,
                bytes_total: bytes.max(done.bytes),
                ..Default::default()
            });
            hold.wish()
        });
        drop(hold);
        let codes = match result {
            Ok(codes) if codes.len() == plan.items.len() => codes,
            Ok(_) => return self.end_admin(job, PluginError::Broken.code()),
            Err(PluginError::Stopped) => return self.summary.cancelled = true,
            Err(PluginError::Failed(code)) => return self.end_admin(job, known(&code)),
            Err(error) => return self.end_admin(job, error.code()),
        };
        let mut first = None;
        for ((path, to), code) in plan.items.iter().zip(codes) {
            match code.as_deref().map(known) {
                None => self.summary.done += 1,
                Some(CANCELLED) => self.summary.cancelled = true,
                Some(code) => {
                    first = first.or(Some(code));
                    self.fail(path, to.as_deref(), code);
                }
            }
        }
        if self.summary.done > 0 {
            self.summary.made = made;
        }
        match first {
            Some(code) => job.failed(code),
            None if self.summary.cancelled => drop(job),
            None => job.done(Some(self.summary.done as u64)),
        }
    }

    /// The helper did nothing at all.
    fn end_admin(&mut self, job: logs::Job, code: &'static str) {
        if code == CANCELLED {
            self.summary.cancelled = true;
            return;
        }
        job.failed(code);
        self.summary.problem = Some(code);
    }

    /// Looks at everything once and finds out what to ask.
    fn plan_admin(&self, task: AdminTask) -> Result<Plan, &'static str> {
        let places = look::protected_places();
        // Counting everything inside can take long, so what is refused is refused before.
        let look = |path: &Path, refused: fn(&Path, &ProtectedPlaces) -> bool| match self.look(path, false)? {
            item if refused(&item.path, &places) => Err(WINDOWS_FOLDER),
            item if item.is_folder => self.look(path, true),
            item => Ok(item),
        };
        let mut looked = Vec::new();
        let (mut replaces, mut dangers) = (0, Vec::new());
        let (work, items) = match &task {
            AdminTask::Carry { items, moving } => {
                few(items.len())?;
                let mut carried = Vec::with_capacity(items.len());
                for (from, to) in items {
                    let (Some(folder), Some(name)) = (to.parent(), to.file_name().and_then(|name| name.to_str()))
                    else {
                        return Err("bad_name");
                    };
                    let from = look(from, if *moving { must_stay } else { |_, _| false })?;
                    let old = match self.look(to, false) {
                        Ok(old) if old.id != from.id => Some(old),
                        Ok(_) | Err("not_found") => None,
                        Err(code) => return Err(code),
                    };
                    replaces += usize::from(old.is_some());
                    looked.push(from.clone());
                    carried.push(Carry { from, into: self.look(folder, false)?, name: name.into(), replaces: old });
                }
                let into = carried.iter().map(|item| item.into.path.join(&item.name)).collect::<Vec<_>>();
                let from = looked.iter().filter(|_| *moving).map(|item| item.path.clone());
                dangers = dangers_of(&[into, from.collect()].concat(), &places);
                // Program Files is the usual place for this, and nothing in it is lost.
                dangers.retain(|danger| *danger == Danger::SystemFolder);
                let work = if *moving { AdminWork::Move(carried) } else { AdminWork::Copy(carried) };
                (work, items.iter().map(|(from, to)| (from.clone(), Some(to.clone()))).collect())
            }
            AdminTask::Delete(items) => {
                few(items.len())?;
                for item in items {
                    looked.push(look(item, must_stay)?);
                }
                dangers = dangers_of(&looked.iter().map(|item| item.path.clone()).collect::<Vec<_>>(), &places);
                (AdminWork::Delete(looked.clone()), items.iter().map(|item| (item.clone(), None)).collect())
            }
            AdminTask::New { inside, name, kind } => {
                let into = self.look(inside, false)?;
                let is_folder = *kind == ItemKind::Folder;
                (AdminWork::New { into, name: name.clone(), is_folder }, vec![(inside.join(name), None)])
            }
            AdminTask::TakeOwnership(path) => {
                let item = look(path, belongs_to_windows)?;
                looked.push(item.clone());
                (AdminWork::TakeOwnership(item), vec![(path.clone(), None)])
            }
            AdminTask::GiveBack(taken) => (AdminWork::GiveBack(taken.number), vec![(taken.path.clone(), None)]),
        };
        let inside = |sum: fn(&Seen) -> u64| looked.iter().map(sum).sum::<u64>();
        let question = AdminQuestion {
            task,
            count: looked.len() as u64 + inside(|item| item.inside.map_or(0, |inside| inside.items)),
            bytes: inside(|item| item.inside.map_or(item.size, |inside| inside.bytes)),
            counted_all: looked.iter().all(|item| !item.is_folder || item.inside.is_some()),
            replaces,
            dangers,
        };
        Ok(Plan { work, items, question })
    }

    /// How an item looks now. Links and short names above it are resolved, because the helper refuses them.
    fn look(&self, path: &Path, deep: bool) -> Result<Seen, &'static str> {
        let real = match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) => look::real(folder).join(name),
            _ => look::real(path),
        };
        let stopped = || self.talk.stopped();
        let seen = Held::look(&real, deep, &stopped).map_err(|error| match error.kind() {
            io::ErrorKind::Unsupported => NOT_LOCAL,
            io::ErrorKind::InvalidInput => "bad_name",
            _ => OperationError::from(error).code(),
        })?;
        // The helper gets text, and such a name would become another one.
        if seen.path.to_str().is_none() { Err("bad_name") } else { Ok(seen) }
    }
}

const CANCELLED: &str = "cancelled";

fn few(items: usize) -> Result<(), &'static str> {
    if items > MOST_ITEMS { Err("too_many") } else { Ok(()) }
}

fn dangers_of(items: &[ItemPath], places: &ProtectedPlaces) -> Vec<Danger> {
    check_delete(DeleteRequest { items, count: 0, has_bin: false, skip_bin: true }, places).dangers
}

/// The helper's code as one of ours. What a plugin sends is never shown or logged as it is.
fn known(code: &str) -> &'static str {
    const KNOWN: [&str; 27] = [
        NEEDS_RIGHTS,
        "already_exists",
        "bad_name",
        CANCELLED,
        "changed",
        "cloud_unavailable",
        "disk_full",
        "drive_gone",
        "empty_name",
        "ends_with_dot_or_space",
        "file_too_large",
        "forbidden_character",
        "has_links",
        "has_other_names",
        "in_use",
        "into_itself",
        "kept_both",
        "name_too_long",
        "not_found",
        NOT_LOCAL,
        "path_too_long",
        "read_only_drive",
        "reserved_name",
        "rights_left",
        "too_many",
        WINDOWS_FOLDER,
        "failed",
    ];
    KNOWN.into_iter().find(|known| *known == code).unwrap_or("failed")
}

impl Operations {
    /// What this user took ownership of and has not given back, newest first. Sends one answer.
    pub fn taken(&self) -> io::Result<Running<Vec<TakenRights>>> {
        let folder = self.rights_notes.clone().or_else(|| Some(admin_folder().ok()?.join("rights")));
        Running::start("taken", move |events, _| {
            events.send(folder.map(|folder| read_notes(&folder)).unwrap_or_default());
        })
    }
}

/// Windows lets each user read only their own notes.
fn read_notes(folder: &Path) -> Vec<TakenRights> {
    let read = |path: PathBuf| {
        let number = path.file_stem()?.to_str()?.parse().ok()?;
        let is_small = path.metadata().ok()?.len() <= LARGEST_NOTE;
        let note: RightsNote = serde_json::from_slice(&fs::read(path).ok().filter(|_| is_small)?).ok()?;
        Some(TakenRights { number, path: note.path, when: note.when })
    };
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut taken: Vec<_> = entries.filter_map(|entry| read(entry.path())).collect();
    taken.sort_by_key(|taken| std::cmp::Reverse(taken.when));
    taken
}

#[cfg(test)]
#[path = "../../tests/unit/operations/admin.rs"]
mod tests;
