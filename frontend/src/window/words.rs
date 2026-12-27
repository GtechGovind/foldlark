//! Turns codes and places into the words the user reads.

use std::path::Path;

use backend_core::{
    actions::Needs,
    navigation::{Place, address_parts},
};
use backend_engine::drives::{Drive, DriveKind, DriveState};

use crate::ui::text::t;

/// The name of a place for tabs, titles and the address bar.
pub fn place_name(place: &Place, drives: &[Drive]) -> String {
    match place {
        Place::Home => t("window.home").into(),
        Place::RecycleBin => t("window.recycle_bin").into(),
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
        Place::RecycleBin => Some("trash"),
        Place::Folder(folder) if folder.parent().is_none() => Some("drive"),
        Place::Folder(_) => None,
    }
}

/// Why an action cannot run now.
pub fn blocked(needs: Needs) -> &'static str {
    match needs {
        Needs::Selection => "window.blocked.nothing_selected",
        Needs::OneItem => "window.blocked.not_one_selected",
        Needs::Folder => "window.blocked.not_in_folder",
        Needs::RecycleBin => "window.blocked.not_in_recycle_bin",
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
mod tests {
    use super::*;
    use backend_core::{actions::ACTIONS, settings::SettingsError};
    use backend_engine::drives::{Space, Volume};

    #[test]
    fn drives_and_folders_have_plain_names() {
        let volume = |name: &str| Volume { name: name.into(), file_system: "NTFS".into(), space: Space::default() };
        let drive = |letter: char, kind, state| Drive { root: format!(r"{letter}:\").into(), kind, state };
        let drives = [
            drive('C', DriveKind::Fixed, DriveState::Ready(volume(""))),
            drive('D', DriveKind::Fixed, DriveState::Ready(volume("Work"))),
            drive('E', DriveKind::Removable, DriveState::NotAnswering),
        ];
        assert_eq!(drives.each_ref().map(drive_name), ["Local disk (C:)", "Work (D:)", "USB drive (E:)"]);
        assert_eq!(folder_name(Path::new(r"D:\"), &drives), "Work (D:)");
        assert_eq!(folder_name(Path::new(r"F:\"), &drives), "F:");
        assert_eq!(folder_name(Path::new(r"D:\Plans"), &drives), "Plans");
        assert_eq!(folder_name(Path::new(r"\\server\share"), &drives), r"\\server\share");
    }

    #[test]
    fn every_reason_has_words() {
        for needs in ACTIONS.iter().flat_map(|action| action.needs) {
            assert_ne!(t(blocked(*needs)), blocked(*needs));
        }
        for code in ["not_found", "access_denied", "no_app", "failed", "drive_gone", "other"] {
            assert_ne!(t(not_opened(code)), not_opened(code));
            assert_ne!(t(not_listed(code)), not_listed(code));
        }
        use SettingsError::{AccessDenied, Broken, DiskFull, Failed, ReadOnly};
        for error in [AccessDenied, Broken, DiskFull, Failed, ReadOnly] {
            assert_ne!(t(settings_problem(error.code())), settings_problem(error.code()));
        }
    }

    /// Looks through the source, because a missing key would only show when its screen is open.
    #[test]
    fn every_text_of_these_folders_is_in_the_language_file() {
        let mut found = 0;
        for folder in ["window", "app", "ui"] {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(folder);
            for file in std::fs::read_dir(folder).unwrap() {
                let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
                for key in text.split('"').filter(|part| {
                    part.strip_prefix("window.").is_some_and(|rest| !rest.is_empty())
                        && !part.contains(char::is_whitespace)
                }) {
                    let key: &'static str = key.to_string().leak();
                    assert_ne!(t(key), key, "{key} has no text");
                    found += 1;
                }
            }
        }
        assert!(found > 50);
    }
}
