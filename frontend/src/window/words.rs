//! Turns codes and places into the words the user reads.

use std::path::Path;

use backend_core::{
    actions::Needs,
    navigation::{Place, address_parts},
};
use backend_engine::{
    bitlocker::Protection,
    drives::{Drive, DriveKind, DriveState},
};

use crate::{menus::Tools, tools, ui::text::t};

/// The name of a place for tabs, titles and the address bar.
pub fn place_name(place: &Place, drives: &[Drive]) -> String {
    match place {
        Place::Home => t("window.home").into(),
        Place::Settings => t("settings.title").into(),
        Place::RecycleBin => t("window.recycle_bin").into(),
        Place::Tool(tool) => t(tools::title(*tool)).into(),
        Place::Folder(folder) => folder_name(folder, drives),
    }
}

/// A folder's own name. A drive is shown as in the sidebar.
pub fn folder_name(folder: &Path, drives: &[Drive]) -> String {
    match drives.iter().find(|drive| drive.root == folder) {
        Some(drive) => drive_name(drive),
        None => address_parts(folder).pop().map(|part| part.name).unwrap_or_default(),
    }
}

/// Such as "Work (D:)".
pub fn drive_name(drive: &Drive) -> String {
    let letter = drive.root.to_string_lossy();
    let letter = letter.trim_end_matches('\\');
    let name = match &drive.state {
        DriveState::Ready(volume) if !volume.name.is_empty() => volume.name.as_str(),
        _ => match drive.kind {
            DriveKind::Fixed => t("window.drive.fixed"),
            DriveKind::Removable => t("window.drive.removable"),
            DriveKind::Network => t("window.drive.network"),
            DriveKind::Disc => t("window.drive.disc"),
            DriveKind::Memory => t("window.drive.memory"),
            DriveKind::Unknown => t("window.drive.unknown"),
        },
    };
    format!("{name} ({letter})")
}

/// The icon of a place in a tab. `None` is the yellow folder.
pub fn place_icon(place: &Place) -> Option<&'static str> {
    match place {
        Place::Home => Some("home"),
        Place::Settings => Some("gear"),
        Place::RecycleBin => Some("trash"),
        Place::Tool(tool) => Some(tools::icon(*tool)),
        Place::Folder(folder) if folder.parent().is_none() => Some("drive"),
        Place::Folder(_) => None,
    }
}

/// Whether the tools of Windows can do something with such a drive.
pub fn has_tools(kind: DriveKind) -> bool {
    matches!(kind, DriveKind::Fixed | DriveKind::Removable)
}

/// What the menu of a drive offers. `protection` is what BitLocker says, when it was asked.
pub fn tools(drive: &Drive, protection: Option<Protection>) -> Tools {
    match &drive.state {
        DriveState::Unavailable(error) if error.code() == "locked" && drive.root.parent().is_none() => Tools::Unlock,
        // The tools know drives by their letter only.
        _ if !has_tools(drive.kind) || drive.root.parent().is_some() => Tools::None,
        _ if protection == Some(Protection::On) => Tools::AllAndLock,
        _ => Tools::All,
    }
}

/// Why an action cannot run now.
pub fn blocked(needs: Needs) -> &'static str {
    match needs {
        Needs::Selection => "window.blocked.nothing_selected",
        Needs::OneItem => "window.blocked.not_one_selected",
        Needs::Folder => "window.blocked.not_in_folder",
        Needs::RecycleBin => "window.blocked.not_in_recycle_bin",
        Needs::Cloud => "window.blocked.not_in_cloud",
        Needs::Clipboard => "window.blocked.nothing_to_paste",
        Needs::Back => "window.blocked.nothing_behind",
        Needs::Forward => "window.blocked.nothing_ahead",
        Needs::Up => "window.blocked.at_the_top",
        Needs::OtherPane => "window.blocked.not_split",
        Needs::OtherFolder => "window.blocked.not_a_folder",
        Needs::Undo => "window.blocked.nothing_to_undo",
        Needs::Redo => "window.blocked.nothing_to_redo",
    }
}

/// Why a file did not open.
pub fn not_opened(code: &str) -> &'static str {
    match code {
        "not_found" => "window.not_opened.missing",
        "access_denied" => "window.not_opened.denied",
        "no_app" => "window.not_opened.no_app",
        _ => "window.not_opened.failed",
    }
}

/// Why a folder's menu in the address bar is empty.
pub fn not_listed(code: &str) -> &'static str {
    match code {
        "access_denied" => "window.not_listed.denied",
        "drive_gone" | "network" => "window.not_listed.unreachable",
        _ => "window.not_listed.failed",
    }
}

/// Why the settings file was not read or saved.
pub fn settings_problem(code: &str) -> &'static str {
    match code {
        "broken" => "window.settings.broken",
        "read_only" => "window.settings.read_only",
        "disk_full" => "window.settings.disk_full",
        _ => "window.settings.failed",
    }
}

/// Why no terminal opened.
pub fn no_terminal(code: &str) -> &'static str {
    match code {
        "not_found" => "window.not_opened.missing",
        _ => "window.no_terminal",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/words.rs"]
mod tests;
