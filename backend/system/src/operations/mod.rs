//! Copies, moves, renames and deletes through Windows' own copy engine, and handles the Recycle Bin.
//!
//! Windows never asks the user anything here. Whoever calls decides conflicts first, by giving
//! every item its full target name and a `replace` flag. Danger checks, the queue and undo are in
//! `backend/core/src/operations`.

mod arrive;
mod between;
mod care;
mod com;
mod edits;
mod error;
mod exact;
mod fast;
mod fast_file;
mod fast_look;
mod hash;
mod items;
mod links;
mod listener;
mod partial;
mod perform;
mod prepare;
mod quick;
mod recycle_bin;
mod safely;
mod signals;
mod streams;
#[cfg(test)]
#[path = "../../tests/unit/operations.rs"]
mod tests;
#[cfg(test)]
#[path = "../../tests/unit/operations/safety.rs"]
mod tests_safety;
mod verify;

pub use arrive::Arriving;
pub use between::is_between_drives;
pub use care::Care;
pub use edits::{apply_edits, clean_up_edits, has_edits, read_field};
pub use error::OperationError;
pub use fast::{Copied, Inside};
pub use hash::{
    Fingerprint, HashError, Hasher, fingerprint, hash_file, hold, is_quick_enough, open_local, quick_fingerprint,
};
pub use links::{Refused, link, link_kinds, save};
pub use partial::remove_partials;
pub use quick::rename_quickly;
pub use recycle_bin::{BinItem, empty_recycle_bin, has_recycle_bin, list_recycle_bin};
pub use signals::Signals;

pub(crate) use com::on_com_thread;
pub(crate) use items::item_at;
pub use items::{shell_path, take_text};
pub(crate) use safely::change_safely;

use std::{ffi::OsStr, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
};
use between::would_lose_links;
use perform::{Runner, Step};
use recycle_bin::remove_note;

/// One item to copy or move. `to` is the full new path with its name, not only the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub from: ItemPath,
    pub to: ItemPath,
    /// The user agreed to replace the file there. A folder is never replaced or merged: give the
    /// items inside it one by one.
    pub replace: bool,
}

/// One item to put back from the Recycle Bin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restore {
    /// Where the item is in the bin, from [`BinItem::in_bin`] or [`Outcome::now_at`].
    pub in_bin: ItemPath,
    /// The original place, or another name when that one is taken.
    pub to: ItemPath,
}

/// What a job should do.
#[derive(Clone, Copy, Debug)]
pub enum Work<'a> {
    Copy(&'a [Transfer]),
    Move(&'a [Transfer]),
    /// To the Recycle Bin. What the bin cannot take fails with `NoRecycleBin` and stays.
    Recycle(&'a [ItemPath]),
    /// For good. This cannot be undone.
    Delete(&'a [ItemPath]),
}

/// How one item ended. The list has the same order as the items that were given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Where the item is now. For a deleted item this is its place in the Recycle Bin.
    pub now_at: Option<ItemPath>,
    /// `None` means it was done completely. A folder can have both a new place and a failure inside.
    pub failed: Option<OperationError>,
}

/// How far a job is. Items count everything inside folders too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Failures since the last report, by position in the given list. Cancelled items are left out.
    pub failures: Vec<(usize, OperationError)>,
}

/// Does `work` and says how every item ended. One item that fails does not stop the others.
///
/// `report` is called about ten times a second. When `stopped` turns true, the file being copied
/// is removed again and the items that were not finished end as `Cancelled`.
pub fn run(
    work: Work<'_>,
    stopped: &dyn Fn() -> bool,
    report: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, OperationError> {
    Ok(run_with(work, Care::default(), Signals { stopped, paused: &|| false }, report)?.outcomes)
}

/// Like [`run`], for work that can also stand still or takes more care. It says which files inside a copied folder
/// did not work.
pub fn run_with(
    work: Work<'_>,
    care: Care,
    signals: Signals<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Copied, OperationError> {
    let job = Job::start(events::OPERATION_RUN);
    let whole = |outcomes| Copied { outcomes, inside: Vec::new() };
    let result = match work {
        Work::Copy(list) => fast::copy(list, care, false, signals, report),
        // Windows' engine cannot compare, and forgets who may use a file.
        Work::Move(list) if (care.verify || care.exact) && list.iter().all(is_between_drives) => {
            fast::copy(list, care, true, signals, report)
        }
        Work::Move(list) if would_lose_links(list, signals.stopped) => fast::copy(list, care, true, signals, report),
        Work::Move(list) => run_all(list, Step::Move, care, signals, report).map(whole),
        Work::Recycle(list) => run_all(list, |item| Step::Recycle { item }, care, signals, report).map(whole),
        Work::Delete(list) => run_all(list, |item| Step::Delete { item }, care, signals, report).map(whole),
    };
    end_job(job, result.as_ref().map(|copied| copied.outcomes.as_slice()).map_err(|reason| *reason));
    result
}

/// Gives `item` a new name in the same folder. Never replaces. Returns the new path.
pub fn rename(item: &Path, name: &OsStr) -> Result<ItemPath, OperationError> {
    let job = Job::start(events::OPERATION_RENAME);
    run_one(job, Step::Rename { item, name })
}

/// Makes an empty folder or file at `path`. Never replaces. Returns where it is.
pub fn create(path: &Path, kind: ItemKind) -> Result<ItemPath, OperationError> {
    let job = Job::start(events::OPERATION_RUN);
    run_one(job, Step::Create { path, kind })
}

/// Puts items back from the Recycle Bin, and makes their folder again when it is gone.
///
/// Never replaces: when the place is taken, that item fails with `AlreadyExists` and stays in the bin.
pub fn restore(
    items: &[Restore],
    signals: Signals<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, OperationError> {
    let job = Job::start(events::RECYCLE_RESTORE);
    let result =
        run_all(items, |item| Step::Restore { in_bin: &item.in_bin, to: &item.to }, Care::default(), signals, report);
    for (item, outcome) in items.iter().zip(result.iter().flatten()) {
        if outcome.failed.is_none() {
            remove_note(&item.in_bin);
        }
    }
    end_job(job, result.as_deref().map_err(|reason| *reason));
    result
}

fn run_all<'a, T>(
    list: &'a [T],
    step: impl Fn(&'a T) -> Step<'a>,
    care: Care,
    signals: Signals<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Vec<Outcome>, OperationError> {
    let mut runner = Runner::new(list.len(), care, signals, report);
    runner.run(&list.iter().map(step).enumerate().collect::<Vec<_>>())?;
    Ok(runner.finish())
}

/// Runs a single short step that is not worth stopping halfway.
fn run_one(job: Job, step: Step<'_>) -> Result<ItemPath, OperationError> {
    let signals = Signals { stopped: &|| false, paused: &|| false };
    let result = run_all(&[step], |step| *step, Care::default(), signals, &mut |_| {});
    end_job(job, result.as_deref().map_err(|reason| *reason));
    match result?.pop() {
        Some(Outcome { now_at: Some(path), failed: None }) => Ok(path),
        Some(Outcome { failed: Some(reason), .. }) => Err(reason),
        _ => Err(OperationError::Failed),
    }
}

/// Writes how the job ended. A job where something worked is done, and also says how much failed.
fn end_job(job: Job, result: Result<&[Outcome], OperationError>) {
    let outcomes = match result {
        Ok(outcomes) => outcomes,
        Err(reason) => return job.failed(reason.code()),
    };
    if outcomes.iter().any(|outcome| outcome.failed == Some(OperationError::Cancelled)) {
        return drop(job);
    }
    let failures = outcomes.iter().filter_map(|outcome| outcome.failed);
    let failed = failures.clone().count();
    match failures.clone().next() {
        Some(reason) if failed == outcomes.len() => return job.failed(reason.code()),
        Some(_) => job.step(".items_failed", Some(failed as u64)),
        None => {}
    }
    job.done(Some((outcomes.len() - failed) as u64));
}
