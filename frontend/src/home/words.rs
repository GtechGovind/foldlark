//! Turns what the engine knows into the short texts on Home.

use std::{path::Path, time::SystemTime};

use backend_core::{
    home::{Never, Reason, When},
    items::{ItemPath, day_of},
};
use backend_engine::home::{Drive, DriveKind, DriveState};
use gpui::{Rgba, SharedString};

use crate::{
    files::words::date,
    ui::{
        text::{size, t, t_with},
        theme::Colors,
    },
};

/// The one plain reason under a suggestion.
pub fn reason(reason: &Reason, is_app: bool) -> SharedString {
    let when = |when: &When, keys: [&'static str; 4]| match when {
        When::Today => t(keys[0]).into(),
        When::Yesterday => t(keys[1]).into(),
        When::DaysAgo(days) => t_with(keys[2], days).into(),
        When::Earlier => t(keys[3]).into(),
    };
    match reason {
        Reason::Edited(at) => {
            when(at, ["home.edited.today", "home.edited.yesterday", "home.edited.days", "home.edited.earlier"])
        }
        Reason::Opened(at) if is_app => {
            when(at, ["home.used.today", "home.used.yesterday", "home.used.days", "home.used.earlier"])
        }
        Reason::Opened(at) => {
            when(at, ["home.opened.today", "home.opened.yesterday", "home.opened.days", "home.opened.earlier"])
        }
        Reason::OpenedOften(days) => t_with("home.often", days).into(),
        Reason::FilesUsedInside(1) => t("home.inside.one").into(),
        Reason::FilesUsedInside(count) => t_with("home.inside.many", count).into(),
        Reason::UsedWithThisProject(folder) => t_with("home.with_project", name(folder)).into(),
        Reason::InPinnedFolder => t("home.in_pin").into(),
    }
}

/// The key of the longer answer to "Why is this here?".
pub fn detail(reason: &Reason, is_app: bool) -> &'static str {
    match reason {
        Reason::Edited(_) => "home.detail.edited",
        Reason::Opened(_) if is_app => "home.detail.used",
        Reason::Opened(_) => "home.detail.opened",
        Reason::OpenedOften(_) => "home.detail.often",
        Reason::FilesUsedInside(_) => "home.detail.inside",
        Reason::UsedWithThisProject(_) => "home.detail.with_project",
        Reason::InPinnedFolder => "home.detail.in_pin",
    }
}

/// Below a card: its folder and how long ago it was used, or why it is here.
pub fn line(
    folder: &SharedString,
    reason: &SharedString,
    used: Option<SystemTime>,
    now: SystemTime,
    offset: i64,
) -> SharedString {
    if used.is_none() || folder.is_empty() {
        return reason.clone();
    }
    t_with("home.line", folder).replacen("{}", &date(used, now, offset), 1).into()
}

/// The time of something today, such as "16:24", or else its day. `offset` is what the user's clock adds.
pub fn when(used: Option<SystemTime>, now: SystemTime, offset: i64) -> SharedString {
    match used {
        Some(used) if day_of(used, offset) == day_of(now, offset) => clock(used, offset),
        used => date(used, now, offset),
    }
    .into()
}

/// The time on the user's clock, such as "18:31".
pub fn clock(time: SystemTime, offset: i64) -> String {
    let seconds = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() as i64 + offset;
    let minutes = seconds.rem_euclid(24 * 60 * 60) / 60;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The last part of a path, or all of it for a drive or network folder.
pub fn name(path: &Path) -> SharedString {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned().into()
}

/// The folder an item is in, as text.
pub fn place(path: &ItemPath) -> SharedString {
    path.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default().into()
}

/// What a "never suggest" rule hides. An app has only its id here.
pub fn hidden(rule: &Never) -> SharedString {
    match rule {
        Never::Item(path) | Never::Folder(path) => path.to_string_lossy().into_owned().into(),
        Never::App(id) => id.clone().into(),
        Never::FileType(ending) => t_with("home.never.type_name", ending).into(),
    }
}

/// A drive's name and what is known about its space.
pub fn drive(drive: &Drive) -> (SharedString, SharedString) {
    let own_name = match &drive.state {
        DriveState::Ready(volume) if !volume.name.is_empty() => volume.name.as_str(),
        _ => t(match drive.kind {
            DriveKind::Removable => "home.drive.usb",
            DriveKind::Network => "home.drive.network",
            DriveKind::Disc => "home.drive.disc",
            DriveKind::Unknown | DriveKind::Fixed | DriveKind::Memory => "home.drive.local",
        }),
    };
    let letter = drive.root.to_string_lossy();
    let state = match &drive.state {
        DriveState::Waiting => t("home.drive.waiting").into(),
        DriveState::Ready(volume) => t_with("home.drive.free", size(volume.space.free)).into(),
        // A card reader without a card, or a disc drive without a disc.
        DriveState::Unavailable(error) if error.code() == "drive_gone" => t("home.drive.empty").into(),
        DriveState::Unavailable(_) => t("home.drive.closed").into(),
        DriveState::NotAnswering => t("home.drive.silent").into(),
    };
    (format!("{own_name} ({})", letter.trim_end_matches('\\')).into(), state)
}

/// The colour of a file's sheet, by its ending.
pub fn color(path: &Path, colors: &Colors) -> Rgba {
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    match ending.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "tif" | "tiff" | "svg" | "psd" | "ico" => {
            colors.image
        }
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "mp3" | "wav" | "flac" | "m4a" | "ogg" => colors.video,
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" => colors.sheet,
        "pdf" => colors.pdf,
        "zip" | "7z" | "rar" | "tar" | "gz" | "iso" => colors.archive,
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "cs" | "java" | "go" | "html" | "css"
        | "json" | "toml" | "yaml" | "yml" | "xml" | "sql" | "sh" | "ps1" | "bat" => colors.code,
        _ => colors.document,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/home/words.rs"]
mod tests;
