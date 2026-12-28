//! What the panel says, in plain words from the language file.

use std::{
    fmt::Display,
    path::Path,
    time::{Duration, SystemTime},
};

use backend_core::{
    items::{ItemPath, day_of},
    navigation::{address_parts, is_remote},
    operations::journal::{HistoryEntry, OperationKind},
};
use backend_engine::{
    cloud::Download,
    operations::{Failure, Task},
};

use super::{Work, admin, errors::error};
use crate::{
    files::words::date,
    ui::text::{number, size, t, t_with},
};

/// The text for `key` with each `{}` replaced by the next value. Values may hold `{}` themselves.
pub fn fill(key: &'static str, values: &[&dyn Display]) -> String {
    let mut parts = t(key).split("{}");
    let mut text = parts.next().unwrap_or_default().to_string();
    for (at, part) in parts.enumerate() {
        if let Some(value) = values.get(at) {
            text += &value.to_string();
        }
        text += part;
    }
    text
}

/// The last part of a path. A whole drive has only its letter, and a server its name.
pub fn name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        // Which server or Linux system it is.
        None if is_remote(path) => address_parts(path).pop().map(|part| part.name).unwrap_or_default(),
        None => path.display().to_string(),
    }
}

/// The name of the folder that holds `path`.
pub fn folder(path: &Path) -> String {
    path.parent().map(name).unwrap_or_default()
}

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const TWO_DAYS: u64 = 2 * DAY;

/// Such as "6 min ago".
pub fn ago(date: SystemTime, now: SystemTime) -> String {
    let seconds = now.duration_since(date).unwrap_or_default().as_secs();
    match seconds {
        0..MINUTE => t("transfers.date.now").into(),
        MINUTE..HOUR => t_with("transfers.date.minutes", seconds / MINUTE),
        HOUR..DAY => t_with("transfers.date.hours", seconds / HOUR),
        DAY..TWO_DAYS => t("transfers.date.day").into(),
        _ => t_with("transfers.date.days", seconds / DAY),
    }
}

/// When a file was changed. Exact on the same day, where two versions are often close to each other.
pub fn changed(date: Option<SystemTime>, now: SystemTime) -> String {
    let Some(date) = date else { return t("transfers.date.unknown").into() };
    let seconds = now.duration_since(date).unwrap_or_default().as_secs();
    match seconds {
        0..MINUTE => t("transfers.changed.now").into(),
        HOUR..DAY => fill("transfers.changed.hours", &[&(seconds / HOUR), &(seconds % HOUR / MINUTE)]),
        _ => t_with("transfers.changed", ago(date, now)),
    }
}

fn left(time: Duration) -> String {
    let seconds = time.as_secs();
    match seconds {
        0..MINUTE => t("transfers.left.seconds").into(),
        MINUTE..HOUR => t_with("transfers.left.minutes", seconds.div_ceil(MINUTE)),
        _ => fill("transfers.left.hours", &[&(seconds / HOUR), &(seconds % HOUR / MINUTE)]),
    }
}

/// One item by its name, more of them by their number.
pub fn some(items: &[ItemPath]) -> String {
    match items {
        [one] => name(one),
        many => t_with("transfers.items", many.len()),
    }
}

/// Such as "Copying 12 items to Photos".
pub fn task_title(task: &Task) -> String {
    match task {
        Task::Copy { items, to } => fill("transfers.task.copy", &[&some(items), &name(to)]),
        Task::Move { items, to } => fill("transfers.task.move", &[&some(items), &name(to)]),
        Task::Again { items, moving } => {
            let key = if *moving { "transfers.task.move" } else { "transfers.task.copy" };
            let what = match items.as_slice() {
                [(from, _)] => name(from),
                many => t_with("transfers.items", many.len()),
            };
            fill(key, &[&what, &items.first().map(|(_, to)| folder(to)).unwrap_or_default()])
        }
        Task::Rename { item, .. } => t_with("transfers.task.rename", name(item)),
        Task::RenameMany(items) => match items.as_slice() {
            [(item, _)] => t_with("transfers.task.rename", name(item)),
            many => t_with("transfers.task.rename", t_with("transfers.items", many.len())),
        },
        Task::New { name, .. } | Task::NewFrom { name, .. } | Task::Save { name, .. } => {
            t_with("transfers.task.new", name)
        }
        Task::Pictures { items, .. } => t_with("transfers.task.pictures", some(items)),
        Task::Split { item, .. } => t_with("transfers.task.split", name(item)),
        Task::Sort(files) => t_with("transfers.task.sort", number(files.len())),
        Task::Join(first) => t_with("transfers.task.join", name(first)),
        Task::Link { items, .. } => t_with("transfers.task.link", some(items)),
        Task::Gather { items, .. } => t_with("transfers.task.gather", some(items)),
        Task::Nest { names, .. } => t_with("transfers.task.new", names.join("\\")),
        Task::Delete { items, forever: true, .. } => t_with("transfers.task.delete", some(items)),
        Task::Delete { items, forever: false, .. } => t_with("transfers.task.recycle", some(items)),
        Task::DeleteCopies { .. } => t("transfers.task.copies").into(),
        Task::Sync { folders, .. } => fill("transfers.task.sync", &[&name(&folders.left.0), &name(&folders.right.0)]),
        Task::Edit { items, .. } => t_with("transfers.task.edit", some(items)),
        // Files in the bin have names that mean nothing to people.
        Task::Restore(items) if items.len() == 1 => t("transfers.task.restore_one").into(),
        Task::Restore(items) => t_with("transfers.task.restore", items.len()),
        Task::Import(import) => t_with("transfers.task.import", name(&import.to)),
        Task::EmptyRecycleBin(_) => t("transfers.task.empty_bin").into(),
        Task::Open(items) => t_with("transfers.task.open", some(items)),
        Task::Undo(_) => t("transfers.task.undo").into(),
        Task::Redo(_) => t("transfers.task.redo").into(),
        Task::ForgetHistory => t("transfers.task.forget").into(),
        Task::Extract { archives, to, .. } => fill("transfers.task.extract", &[&some(archives), &name(to)]),
        Task::Pack { to, .. } => t_with("transfers.task.new", name(to)),
        Task::Burn(items) => t_with("transfers.task.burn", some(items)),
        Task::Test(archives) => t_with("transfers.task.test", some(archives)),
        Task::Fetch { items, .. } => t_with("transfers.task.fetch", some(items)),
        Task::Admin(task) => admin::title(task),
    }
}

/// What waiting for a busy file is called.
pub fn when_free(task: &Task) -> &'static str {
    if matches!(task, Task::Delete { .. } | Task::DeleteCopies { .. }) {
        "transfers.when_free.delete"
    } else {
        "transfers.when_free"
    }
}

/// The icon of work that runs.
pub fn task_icon(task: &Task) -> &'static str {
    match task {
        Task::Copy { .. } | Task::Again { moving: false, .. } | Task::Import(_) => "copy",
        Task::Move { .. } | Task::Again { moving: true, .. } => "move",
        Task::Rename { .. } | Task::RenameMany(_) | Task::Edit { .. } => "edit",
        Task::Sync { .. } => "refresh",
        Task::New { .. } | Task::NewFrom { .. } | Task::Nest { .. } | Task::Save { .. } => "plus",
        Task::Pictures { .. } => "image",
        Task::Split { .. } => "split",
        Task::Join(_) => "file",
        Task::Sort(_) => "filter",
        Task::Link { .. } => "link",
        Task::Gather { .. } => "folder-plus",
        Task::ForgetHistory => "clock",
        Task::Delete { .. } | Task::DeleteCopies { .. } | Task::EmptyRecycleBin(_) => "trash",
        Task::Restore(_) | Task::Undo(_) => "undo",
        Task::Redo(_) => "refresh",
        Task::Extract { .. } | Task::Pack { .. } | Task::Fetch { .. } => "zip",
        Task::Burn(_) => "disc",
        Task::Test(_) => "search",
        Task::Admin(_) => "shield",
        Task::Open(_) => "download",
    }
}

/// For the card in the sidebar, such as "Copying to Photos".
pub fn short_title(task: &Task) -> String {
    match task {
        Task::Copy { to, .. } => t_with("transfers.short.copy", name(to)),
        Task::Move { to, .. } => t_with("transfers.short.move", name(to)),
        Task::Again { items, moving } => {
            let key = if *moving { "transfers.short.move" } else { "transfers.short.copy" };
            t_with(key, items.first().map(|(_, to)| folder(to)).unwrap_or_default())
        }
        Task::Delete { .. } => t("transfers.short.delete").into(),
        Task::Extract { to, .. } => t_with("transfers.short.extract", name(to)),
        other => task_title(other),
    }
}

/// Such as "112 MB/s".
pub fn speed(bytes: u64) -> String {
    t_with("transfers.speed", size(bytes))
}

/// The title of work in the panel and the line below it. One failed item is told by its name.
pub(super) fn told(work: &Work) -> (String, String) {
    match work.failures.as_slice() {
        [one] if work.job.is_none() && !has_more_to_tell(work) => {
            let path = one.to.as_ref().unwrap_or(&one.path);
            (t_with("transfers.failed", name(path)), error(one.code).into())
        }
        [] if let Task::Test(archives) = &work.task
            && work.is_proved() =>
        {
            (t_with("transfers.tested", some(archives)), detail(work))
        }
        _ => (task_title(&work.task), detail(work)),
    }
}

fn has_more_to_tell(work: &Work) -> bool {
    let end = &work.summary;
    end.cancelled || end.identical > 0 || end.cannot_undo > 0 || end.problem.is_some() || end.history_problem.is_some()
}

/// How far work is, or how it ended.
pub(super) fn detail(work: &Work) -> String {
    let now = &work.progress;
    if work.job.is_some() {
        if work.stopping {
            return t("transfers.stopping").into();
        }
        if work.conflict.is_some() {
            return t("transfers.asks").into();
        }
        if work.waiting && !work.paused {
            return t("transfers.waiting").into();
        }
        if now.items_total == 0 && now.bytes_total == 0 && work.paused {
            return t("transfers.paused").into();
        }
        if now.items_total == 0 && now.bytes_total == 0 {
            return t("transfers.preparing").into();
        }
        let done = if now.bytes_total > 0 {
            fill("transfers.progress", &[&size(now.bytes_done), &size(now.bytes_total)])
        } else {
            fill("transfers.progress_items", &[&now.items_done, &now.items_total])
        };
        return match now.left {
            _ if work.paused => fill("transfers.joined", &[&t("transfers.paused"), &done]),
            Some(time) => fill("transfers.joined", &[&done, &left(time)]),
            None => done,
        };
    }
    let end = &work.summary;
    let mut lines = Vec::new();
    if end.cancelled {
        // Undo does not know what was done with admin rights.
        let key = if matches!(work.task, Task::Admin(_)) { "transfers.end.stopped" } else { "transfers.end.cancelled" };
        lines.push(t_with(key, end.done));
    }
    lines.extend(end.problem.map(|code| error(code).to_string()));
    let counts = [
        (work.failures.len(), "transfers.end.failed"),
        (end.identical, if end.identical == 1 { "transfers.end.identical_one" } else { "transfers.end.identical" }),
        (end.cannot_undo, "transfers.end.cannot_undo"),
    ];
    lines.extend(counts.into_iter().filter(|(count, _)| *count > 0).map(|(count, key)| t_with(key, count)));
    lines.extend(end.tested.map(|files| t_with("transfers.end.tested", number(files as usize))));
    lines.extend(end.history_problem.map(|code| t_with("transfers.end.history", error(code))));
    lines.join(" ")
}

pub fn failure(failure: &Failure) -> String {
    // The new place has the real name. Files in the Recycle Bin have made-up ones.
    let path = failure.to.as_ref().unwrap_or(&failure.path);
    fill("transfers.failure", &[&name(path), &error(failure.code)])
}

/// Such as "Moved 12 items from Photos".
pub fn entry_title(entry: &HistoryEntry) -> String {
    let what = match entry.steps {
        0 | 1 => name(&entry.example),
        steps => t_with("transfers.items", number(steps as usize)),
    };
    let from = folder(&entry.example);
    match entry.kind {
        OperationKind::Copy => fill("transfers.done.copy", &[&what, &from]),
        OperationKind::Move => fill("transfers.done.move", &[&what, &from]),
        OperationKind::Rename => t_with("transfers.done.rename", what),
        OperationKind::New => t_with("transfers.done.new", what),
        OperationKind::Link => t_with("transfers.done.link", what),
        OperationKind::Gather => t_with("transfers.done.gather", what),
        OperationKind::Delete => t_with("transfers.done.delete", what),
        OperationKind::Edit => t_with("transfers.done.edit", what),
        OperationKind::Restore => t_with("transfers.done.restore", what),
        OperationKind::Import => t_with("transfers.done.import", what),
        OperationKind::Sync => t_with("transfers.done.sync", what),
        OperationKind::Extract => t_with("transfers.done.extract", what),
        OperationKind::Pack => t_with("transfers.done.new", what),
        OperationKind::ChangeArchive => t_with("transfers.done.change", what),
    }
}

/// The icon of work in the history.
pub fn entry_icon(kind: OperationKind) -> &'static str {
    match kind {
        OperationKind::Copy => "copy",
        OperationKind::Move => "move",
        OperationKind::Rename | OperationKind::Edit => "edit",
        OperationKind::New => "plus",
        OperationKind::Link => "link",
        OperationKind::Gather => "folder-plus",
        OperationKind::Delete => "trash",
        OperationKind::Restore => "undo",
        OperationKind::Import => "image",
        OperationKind::Sync => "refresh",
        OperationKind::Extract | OperationKind::Pack | OperationKind::ChangeArchive => "zip",
    }
}

/// The day of a line in the history, such as "Today" or "12 Mar".
pub fn day(time: SystemTime, now: SystemTime, offset: i64) -> String {
    match day_of(now, offset) - day_of(time, offset) {
        ..=0 => t("transfers.today").into(),
        1 => t("transfers.yesterday").into(),
        _ => date(Some(time), now, offset),
    }
}

/// How much comes from the cloud. What is not known is said, not guessed.
pub fn download(download: &Download) -> String {
    match download {
        Download { bytes: 0, is_partial: true, .. } => t("transfers.download.unknown").into(),
        Download { is_partial: true, bytes, .. } => t_with("transfers.download.at_least", size(*bytes)),
        Download { files: 1, bytes, .. } => t_with("transfers.download.one", size(*bytes)),
        Download { files, bytes, .. } => fill("transfers.download.known", &[&number(*files as usize), &size(*bytes)]),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/transfers/words.rs"]
mod tests;
