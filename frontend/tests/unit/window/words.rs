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
    // A server is called as the user calls it, and a Linux system by its name.
    let (server, linux) = (Path::new(r"\\.\@Office\"), Path::new(r"\\wsl.localhost\Ubuntu\"));
    assert_eq!([server, linux].map(|root| folder_name(root, &drives)), ["Office", "Ubuntu"]);
    assert_eq!([server, linux, Path::new(r"D:\")].map(root_icon), ["network", "terminal", "drive"]);
}

#[test]
fn every_reason_has_words() {
    for needs in ACTIONS.iter().flat_map(|action| action.needs) {
        assert_ne!(t(blocked(*needs)), blocked(*needs));
    }
    for code in ["not_found", "access_denied", "no_app", "failed", "drive_gone", "wrong_password", "other"] {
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
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut left: Vec<_> = ["window", "app", "ui"].map(|folder| src.join(folder)).into();
    let mut found = 0;
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        for key in text.split('"').filter(|part| {
            let rest = part.strip_prefix("window.").or_else(|| part.strip_prefix("servers."));
            rest.is_some_and(|rest| !rest.is_empty() && rest != "error.") && !part.contains(char::is_whitespace)
        }) {
            let key: &'static str = key.to_string().leak();
            assert_ne!(t(key), key, "{key} has no text");
            found += 1;
        }
    }
    assert!(found > 50);
}
