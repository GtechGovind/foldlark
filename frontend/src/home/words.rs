//! Turns what the engine knows into the short texts on Home.

use std::{path::Path, time::SystemTime};

use backend_core::{
    home::{Never, Reason, When},
    items::ItemPath,
};
use backend_engine::home::{Drive, DriveKind, DriveState};
use gpui::{Rgba, SharedString};

use crate::ui::{
    text::{t, t_with},
    theme::Colors,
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

/// How long ago, in as few letters as possible.
///
/// `reason` counts days by the calendar, so its number wins: "2 days ago" next to "1 d" looks wrong.
pub fn age(used: Option<SystemTime>, now: SystemTime, reason: &Reason) -> SharedString {
    if let Reason::Edited(When::DaysAgo(days)) | Reason::Opened(When::DaysAgo(days)) = reason {
        return t_with("home.age.days", days).into();
    }
    let Some(used) = used else { return SharedString::default() };
    // A time in the future means that a clock was corrected.
    let minutes = now.duration_since(used).unwrap_or_default().as_secs() / 60;
    match minutes {
        0 => t("home.age.now").into(),
        1..60 => t_with("home.age.minutes", minutes).into(),
        60..1440 => t_with("home.age.hours", minutes / 60).into(),
        _ => t_with("home.age.days", minutes / 1440).into(),
    }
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

/// Bytes the way Windows shows them.
fn size(bytes: u64) -> String {
    let mut size = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB", "TB"] {
        if size < 1024.0 {
            break;
        }
        size /= 1024.0;
        unit = next;
    }
    if size < 10.0 && unit != "B" { format!("{size:.1} {unit}") } else { format!("{size:.0} {unit}") }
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
mod tests {
    use super::*;

    #[test]
    fn the_age_never_disagrees_with_the_reason() {
        let now = SystemTime::now();
        let ago = |hours: u64| now.checked_sub(std::time::Duration::from_secs(hours * 3600));
        assert_eq!(age(ago(36), now, &Reason::Edited(When::DaysAgo(2))), "2 d");
        assert_eq!(age(ago(30), now, &Reason::Edited(When::Yesterday)), "1 d");
        assert_eq!(age(ago(3), now, &Reason::Opened(When::Today)), "3 h");
    }
}
