//! What the panel says, in plain words from the language file.

use std::{
    fmt::Display,
    path::Path,
    time::{Duration, SystemTime},
};

use backend_core::{
    items::ItemPath,
    operations::journal::{HistoryEntry, OperationKind},
};
use backend_engine::operations::{Failure, Task};

use super::Work;
use crate::ui::text::{t, t_with};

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

/// The last part of a path. A whole drive has only its letter.
pub fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// The name of the folder that holds `path`.
pub fn folder(path: &Path) -> String {
    path.parent().map(name).unwrap_or_default()
}

/// Such as "1.9 GB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] =
        ["transfers.size.kb", "transfers.size.mb", "transfers.size.gb", "transfers.size.tb", "transfers.size.pb"];
    if bytes < 1024 {
        return t_with("transfers.size.bytes", bytes);
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    // 1023.5 would be written as "1024 KB".
    while value >= 1023.5 && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    t_with(UNITS[unit], if value < 9.95 { format!("{value:.1}") } else { format!("{value:.0}") })
}

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// Such as "6 min ago".
fn ago(date: SystemTime, now: SystemTime) -> String {
    let seconds = now.duration_since(date).unwrap_or_default().as_secs();
    match seconds {
        0..MINUTE => t("transfers.date.now").into(),
        MINUTE..HOUR => t_with("transfers.date.minutes", seconds / MINUTE),
        HOUR..DAY => t_with("transfers.date.hours", seconds / HOUR),
        _ => t_with("transfers.date.days", seconds / DAY),
    }
}

/// When a file was changed, exact enough to compare two of them.
pub fn changed(date: Option<SystemTime>, now: SystemTime) -> String {
    let Some(date) = date else { return t("transfers.date.unknown").into() };
    let seconds = now.duration_since(date).unwrap_or_default().as_secs();
    match seconds {
        0..MINUTE => t("transfers.changed.now").into(),
        MINUTE..HOUR => t_with("transfers.changed", ago(date, now)),
        HOUR..DAY => fill("transfers.changed.hours", &[&(seconds / HOUR), &(seconds % HOUR / MINUTE)]),
        _ => fill("transfers.changed.days", &[&(seconds / DAY), &(seconds % DAY / HOUR)]),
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
fn some(items: &[ItemPath]) -> String {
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
        Task::New { name, .. } => t_with("transfers.task.new", name),
        Task::Delete { items, forever: true } => t_with("transfers.task.delete", some(items)),
        Task::Delete { items, forever: false } => t_with("transfers.task.recycle", some(items)),
        // Files in the bin have names that mean nothing to people.
        Task::Restore(items) if items.len() == 1 => t("transfers.task.restore_one").into(),
        Task::Restore(items) => t_with("transfers.task.restore", items.len()),
        Task::EmptyRecycleBin(_) => t("transfers.task.empty_bin").into(),
        Task::Undo(_) => t("transfers.task.undo").into(),
        Task::Redo(_) => t("transfers.task.redo").into(),
    }
}

/// The line below the title: how far it is, or how it ended.
pub(super) fn detail(work: &Work) -> String {
    let now = &work.progress;
    if work.job.is_some() {
        if work.stopping {
            return t("transfers.stopping").into();
        }
        if work.waiting {
            return t("transfers.waiting").into();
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
            Some(time) => fill("transfers.joined", &[&done, &left(time)]),
            None => done,
        };
    }
    let end = &work.summary;
    let mut lines = Vec::new();
    if end.cancelled {
        lines.push(t_with("transfers.end.cancelled", end.done));
    }
    lines.extend(end.problem.map(|code| error(code).to_string()));
    let counts = [
        (work.failures.len(), "transfers.end.failed"),
        (end.identical, "transfers.end.identical"),
        (end.cannot_undo, "transfers.end.cannot_undo"),
    ];
    lines.extend(counts.into_iter().filter(|(count, _)| *count > 0).map(|(count, key)| t_with(key, count)));
    lines.extend(end.history_problem.map(|code| t_with("transfers.end.history", error(code))));
    lines.join(" ")
}

pub fn failure(failure: &Failure) -> String {
    // The new place has the real name. Files in the Recycle Bin have made-up ones.
    let path = failure.to.as_ref().unwrap_or(&failure.path);
    fill("transfers.failure", &[&name(path), &error(failure.code)])
}

const ERRORS: [&str; 29] = [
    "transfers.error.access_denied",
    "transfers.error.already_exists",
    "transfers.error.bad_name",
    "transfers.error.cancelled",
    "transfers.error.changed",
    "transfers.error.cloud_unavailable",
    "transfers.error.damaged",
    "transfers.error.deleted_for_good",
    "transfers.error.disk_full",
    "transfers.error.drive_gone",
    "transfers.error.empty_name",
    "transfers.error.ends_with_dot_or_space",
    "transfers.error.failed",
    "transfers.error.file_too_large",
    "transfers.error.folder_missing",
    "transfers.error.forbidden_character",
    "transfers.error.in_use",
    "transfers.error.into_itself",
    "transfers.error.kept_both",
    "transfers.error.missing",
    "transfers.error.name_taken",
    "transfers.error.name_too_long",
    "transfers.error.no_recycle_bin",
    "transfers.error.not_found",
    "transfers.error.not_settled",
    "transfers.error.path_too_long",
    "transfers.error.read_only_drive",
    "transfers.error.reserved_name",
    "transfers.error.too_new",
];

/// What a code of the engine means.
pub fn error(code: &str) -> &'static str {
    let is_it = |key: &&&str| key.strip_prefix("transfers.error.") == Some(code);
    t(ERRORS.iter().find(is_it).copied().unwrap_or("transfers.error.failed"))
}

/// Such as "Moved notes.txt and 11 more".
pub fn entry_title(entry: &HistoryEntry) -> String {
    let example = name(&entry.example);
    let what = match entry.steps {
        0 | 1 => example,
        steps => fill("transfers.and_more", &[&example, &(steps - 1)]),
    };
    let key = match entry.kind {
        OperationKind::Copy => "transfers.done.copy",
        OperationKind::Move => "transfers.done.move",
        OperationKind::Rename => "transfers.done.rename",
        OperationKind::New => "transfers.done.new",
        OperationKind::Delete => "transfers.done.delete",
        OperationKind::Restore => "transfers.done.restore",
    };
    t_with(key, what)
}

/// Such as "Photos, 6 min ago".
pub fn entry_place(entry: &HistoryEntry, now: SystemTime) -> String {
    fill("transfers.joined", &[&folder(&entry.example), &ago(entry.started, now)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_with_brackets_do_not_move_the_others() {
        assert_eq!(fill("transfers.joined", &[&"a{}b", &"c"]), "a{}b, c");
    }

    #[test]
    fn sizes_and_times_are_short() {
        assert_eq!((size(0), size(1536), size(1024 * 1024 - 1)), ("0 bytes".into(), "1.5 KB".into(), "1.0 MB".into()));
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * DAY);
        let before = |seconds| now - Duration::from_secs(seconds);
        assert_eq!(ago(before(5), now), "Just now");
        assert_eq!(ago(before(6 * MINUTE), now), "6 min ago");
        assert_eq!(ago(before(3 * DAY), now), "3 days ago");
        assert_eq!(changed(Some(before(3 * HOUR + 5 * MINUTE)), now), "Changed 3 h 5 min ago");
        assert_eq!(changed(Some(now), now), "Changed just now");
        assert_eq!(changed(Some(before(12 * DAY + 4 * HOUR)), now), "Changed 12 days 4 h ago");
        // A clock that is behind must not make it crash.
        assert_eq!(ago(now + Duration::from_secs(DAY), now), "Just now");
        assert_eq!(left(Duration::from_secs(110)), "about 2 min left");
    }

    #[test]
    fn every_code_of_the_engine_has_words() {
        for key in ERRORS {
            assert_ne!(t(key), key);
        }
        assert_eq!(error("something new"), t("transfers.error.failed"));
        assert_ne!(error("disk_full"), error("something new"));
    }
}
